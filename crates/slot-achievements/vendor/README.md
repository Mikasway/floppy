The rcheevos achievement evaluator 12.5.0 (https://github.com/RetroAchievements/rcheevos),
vendored unmodified as slot for Android ships it. Only the public headers, the runtime, and the
utility and MD5 sources it needs are included. Its MIT license is in `rcheevos/LICENSE` and in
`licenses/rcheevos-MIT.txt` for device bundles.

`build.rs` builds these sources with the crate; a build never downloads C code or needs bindgen.
