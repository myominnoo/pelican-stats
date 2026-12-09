# Named datasets (task M4). R owns every complete dataset; pelican_data is the active one.
pelican_frames <- list()
pelican_active <- ""

pelican_frame_store <- function(name) {
  if (is.null(pelican_data)) stop("no data")
  pelican_frames[[name]] <<- pelican_data
  pelican_active <<- name
}
pelican_frame_change <- function(name) {
  if (is.null(pelican_frames[[name]])) stop(paste("dataset", name, "not found"))
  pelican_data <<- pelican_frames[[name]]
  pelican_active <<- name
  pelican_shape()
}
pelican_frame_drop <- function(name) {
  if (identical(name, pelican_active)) stop("cannot drop the active dataset")
  if (is.null(pelican_frames[[name]])) stop(paste("dataset", name, "not found"))
  pelican_frames[[name]] <<- NULL
}
pelican_frame_rename <- function(old, new) {
  if (is.null(pelican_frames[[old]])) stop(paste("dataset", old, "not found"))
  if (!is.null(pelican_frames[[new]])) stop(paste("dataset", new, "already exists"))
  pelican_frames[[new]] <<- pelican_frames[[old]]
  pelican_frames[[old]] <<- NULL
  if (identical(pelican_active, old)) pelican_active <<- new
}
pelican_frame_copy <- function(from, to) {
  if (is.null(pelican_frames[[from]])) stop(paste("dataset", from, "not found"))
  if (!is.null(pelican_frames[[to]])) stop(paste("dataset", to, "already exists"))
  pelican_frames[[to]] <<- pelican_frames[[from]]
}
