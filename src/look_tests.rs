//! Checks that the Pelican Down look in use has the suite tokens.
#[cfg(test)]
mod tests {
    use crate::look::*;
    use eframe::egui::*;

    fn cc(n: u32) -> Color32 { Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8) }

    #[test]
    fn same_tokens_as_pelican_down() {
        let (l, d) = (of(false), of(true));
        assert_eq!((l.page, l.side, l.card, l.line), (cc(0xf2f1ee), cc(0xe9e8e4), cc(0xfaf9f7), cc(0xcecdcb)));
        assert_eq!((l.ink, l.quiet, l.accent, l.brand), (cc(0x101014), cc(0x5d5c5e), cc(0x1659c4), cc(0x1659c4)));
        assert_eq!((d.page, d.card, d.accent, d.brand), (cc(0x121316), cc(0x1b1c1f), cc(0x74aaff), cc(0x1659c4)));
        assert_eq!((CAPTION, SMALL, BODY, CARD, SECTION), (-3.0, -1.0, 0.0, 1.0, 3.0));
    }

    #[test]
    fn type_scale_from_body() {
        let ctx = Context::default();
        theme(&ctx, 1, 13.0);
        let st = ctx.style();
        assert_eq!(TextStyle::Body.resolve(&st).size, 13.0);
        assert_eq!(TextStyle::Small.resolve(&st).size, 12.0);
        assert_eq!(TextStyle::Monospace.resolve(&st).size, 11.5);
        assert_eq!(st.spacing.interact_size.y, 28.0);
    }
}
