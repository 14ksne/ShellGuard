//! Build modeling: links between `COPY`/`ADD` and executed scripts,
//! per-stage tracking of `USER`, `ARG` and `ENV`, data-flow propagation
//! (EF-04, EF-05, EF-06).
