# Phase 0 environment report

Checked on 2026-12-05 in Asia/Tashkent from the Linux development workspace.

| Area | Observed result |
|---|---|
| OS | Ubuntu 22.04.5 LTS, x86_64, kernel 6.8.0-149-generic |
| Rust | `rustc 1.99.1`, stable toolchain |
| Cargo | `cargo 1.99.1` |
| Bun | `1.3.14` |
| Node.js | `v26.4.0` |
| npm | `12.0.2` |
| Git | `2.34.1` |
| pkg-config | `0.29.2` |
| WebKitGTK | `webkit2gtk-4.1` `2.50.4` available |
| GTK | `gtk+-3.0` `3.24.33` available |
| OpenSSL | `3.0.2` available through pkg-config |
| Ayatana AppIndicator | `0.5.90` available |
| librsvg | `2.52.5` available |
| libxdo | development package installed; pkg-config module is not exported |
| Git repository | Existing `.git` directory found; no prior commit was present |
| Resolved Tauri | `tauri 2.13.0`, `tauri-build 2.8.0` in `Cargo.lock` |
| Resolved frontend | React `19.3.1`, Vite `7.3.8`, Tailwind `4.3.5`, Vitest `4.1.12` from `bun.lock` |

## Compatibility basis

The official [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)
document specifies WebKitGTK 4.1 and the supporting Ubuntu development packages
used by the Phase 0 CI workflow. The [Tauri distribution documentation](https://v2.tauri.app/distribute/appimage/)
identifies Ubuntu 22.04 as a suitable Linux baseline for WebKitGTK 4.1 builds.
The [Tauri app-icon documentation](https://v2.tauri.app/develop/icons/) was used
to generate the checked-in desktop icon assets from the original SVG source.

## Limitations

- This runner can perform Linux checks only. Windows and macOS validation is
  delegated to native GitHub Actions runners.
- The initial sandbox did not resolve package registries; an approved networked
  command was used to generate `Cargo.lock` and `bun.lock`.
- No Tauri application window was launched in this headless environment.
- No credentials, live accounts, remote APIs or external AI providers were used.
