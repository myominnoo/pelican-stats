//! Typed, versioned procedures that the AI may select.
use crate::data::{Col, Dataset};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub const PROCEDURES_JSON: &str = include_str!("../registry/procedures.json");

#[derive(Debug, Deserialize)]
pub struct Registry {
    pub version: u32,
    pub procedures: Vec<Procedure>,
}

#[derive(Debug, Deserialize)]
pub struct Procedure {
    pub id: String,
    pub title: String,
    pub stata_command: String,
    pub r_function: String,
    pub arguments: Vec<Argument>,
    pub checks: Vec<Check>,
    pub output_type: OutputType,
    pub example_prompts: Vec<String>,
    pub version: String,
}

#[derive(Debug, Deserialize)]
pub struct Argument {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ArgumentType,
    pub required: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentType {
    Variable,
    VariableList,
    Boolean,
}

#[derive(Debug, Deserialize)]
pub struct Check {
    #[serde(rename = "type")]
    pub kind: CheckType,
    pub argument: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckType {
    Numeric,
    Categorical,
    EnoughObservations,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputType {
    Table,
    Model,
}

#[derive(Debug, Deserialize, PartialEq)]
pub struct Selection {
    pub procedure: String,
    #[serde(default)]
    pub arguments: BTreeMap<String, Value>,
}

pub fn shipped() -> Result<Registry, String> {
    serde_json::from_str(PROCEDURES_JSON).map_err(|e| format!("procedures.json: {e}"))
}

pub fn selection(text: &str) -> Result<Selection, String> {
    let json = text.trim().trim_start_matches("```json").trim_start_matches("```")
        .trim_end_matches("```").trim();
    serde_json::from_str(json).map_err(|e| format!("The AI returned invalid procedure JSON: {e}"))
}

pub fn validate_args<'a>(registry: &'a Registry, selected: &Selection, data: &Dataset) -> Result<&'a Procedure, String> {
    let procedure = registry.procedures.iter().find(|p| p.id == selected.procedure)
        .ok_or_else(|| format!("Unknown procedure {:?}.", selected.procedure))?;
    for name in selected.arguments.keys() {
        if !procedure.arguments.iter().any(|argument| argument.name == *name) {
            return Err(format!("{} does not accept argument {name:?}.", procedure.id));
        }
    }
    for argument in &procedure.arguments {
        let value = selected.arguments.get(&argument.name).filter(|value| !value.is_null());
        if argument.required && value.map(value_is_empty).unwrap_or(true) {
            return Err(format!("{} requires argument {:?}.", procedure.id, argument.name));
        }
        if let Some(value) = value {
            match argument.kind {
                ArgumentType::Variable => { variable_names(value, false)?; }
                ArgumentType::VariableList => { variable_names(value, true)?; }
                ArgumentType::Boolean if !value.is_boolean() => return Err(format!("Argument {:?} must be true or false.", argument.name)),
                ArgumentType::Boolean => {}
            }
        }
    }
    for check in &procedure.checks {
        match check.kind {
            CheckType::Numeric => {
                for name in checked_names(procedure, selected, check)? {
                    let var = find_variable(data, name)?;
                    if !matches!(*var.col, Col::Num(_)) { return Err(format!("Variable {name:?} must be numeric.")); }
                }
            }
            CheckType::Categorical => {
                for name in checked_names(procedure, selected, check)? { find_variable(data, name)?; }
            }
            CheckType::EnoughObservations => check_observations(procedure, selected, data)?,
        }
    }
    Ok(procedure)
}

fn value_is_empty(value: &Value) -> bool { value.as_array().is_some_and(Vec::is_empty) || value.as_str().is_some_and(str::is_empty) }

fn variable_names(value: &Value, list: bool) -> Result<Vec<&str>, String> {
    if !list { return value.as_str().map(|name| vec![name]).ok_or_else(|| "A variable must be one variable name.".into()); }
    value.as_array().ok_or_else(|| String::from("A variable list must be a JSON array of names."))?.iter()
        .map(|item| item.as_str().ok_or_else(|| String::from("Every variable list item must be a name."))).collect()
}

fn checked_names<'a>(procedure: &Procedure, selected: &'a Selection, check: &Check) -> Result<Vec<&'a str>, String> {
    let Some(name) = &check.argument else { return Ok(Vec::new()); };
    let Some(value) = selected.arguments.get(name).filter(|value| !value.is_null()) else { return Ok(Vec::new()); };
    let list = procedure.arguments.iter().find(|argument| argument.name == *name)
        .is_some_and(|argument| matches!(argument.kind, ArgumentType::VariableList));
    variable_names(value, list)
}

fn find_variable<'a>(data: &'a Dataset, name: &str) -> Result<&'a crate::data::Var, String> {
    data.find(name).map(|index| &data.vars[index]).ok_or_else(|| format!("Variable {name:?} was not found."))
}

fn check_observations(procedure: &Procedure, selected: &Selection, data: &Dataset) -> Result<(), String> {
    let mut indexes = Vec::new();
    for argument in &procedure.arguments {
        if matches!(argument.kind, ArgumentType::Variable | ArgumentType::VariableList) {
            if let Some(value) = selected.arguments.get(&argument.name) {
                for name in variable_names(value, matches!(argument.kind, ArgumentType::VariableList))? {
                    indexes.push(data.find(name).ok_or_else(|| format!("Variable {name:?} was not found."))?);
                }
            }
        }
    }
    let complete = (0..data.nobs()).filter(|&row| indexes.iter().all(|&index| match &*data.vars[index].col {
        Col::Num(values) => !values[row].is_nan(), Col::Str(values) => !values[row].is_empty(),
    })).count();
    let no_constant = selected.arguments.get("noconstant").and_then(Value::as_bool).unwrap_or(false);
    let parameters = indexes.len().saturating_sub(1) + usize::from(!no_constant);
    if complete <= parameters { Err(format!("{} needs more complete observations than model parameters.", procedure.id)) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads() {
        let registry = shipped().unwrap();
        assert_eq!(registry.version, 1);
        assert_eq!(registry.procedures.len(), 3);
        assert_eq!(
            registry
                .procedures
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["summarize", "tabulate", "regress"]
        );
        for p in registry.procedures {
            assert!(
                !p.title.is_empty() && !p.stata_command.is_empty() && !p.r_function.is_empty()
            );
            assert!(
                !p.arguments.is_empty()
                    && !p.checks.is_empty()
                    && !p.example_prompts.is_empty()
                    && !p.version.is_empty()
            );
        }
    }

    #[test]
    fn validate_args() {
        use crate::data::{Col, Dataset, Var};
        let data = Dataset { vars: vec![
            Var { name: "price".into(), label: String::new(), col: Col::Num(vec![1., 2., 3., 4.]).into() },
            Var { name: "weight".into(), label: String::new(), col: Col::Num(vec![2., 3., 4., 5.]).into() },
            Var { name: "make".into(), label: String::new(), col: Col::Str(vec!["a".into(), "b".into(), "c".into(), "d".into()]).into() },
        ], ..Default::default() };
        let registry = shipped().unwrap();
        let valid = selection(r#"{"procedure":"regress","arguments":{"outcome":"price","predictors":["weight"]}}"#).unwrap();
        assert_eq!(super::validate_args(&registry, &valid, &data).unwrap().id, "regress");
        let wrong_type = selection(r#"{"procedure":"regress","arguments":{"outcome":"make","predictors":["weight"]}}"#).unwrap();
        assert!(super::validate_args(&registry, &wrong_type, &data).unwrap_err().contains("numeric"));
        let missing = selection(r#"{"procedure":"tabulate","arguments":{"chi2":true}}"#).unwrap();
        assert!(super::validate_args(&registry, &missing, &data).unwrap_err().contains("requires"));
        let invented = selection(r#"{"procedure":"summarize","arguments":{"variables":["profit"]}}"#).unwrap();
        assert!(super::validate_args(&registry, &invented, &data).unwrap_err().contains("not found"));
    }
}
