/// The app's commands (`commands.rs`). The app manifest (`build.rs`) puts
/// each under the ACL as `allow-<command>`; `capabilities/default.json`
/// grants them to the `main` window only.
pub const COMMANDS: &[&str] = &[
    "engine_message",
    "stop_worker",
    "choose_diagram",
    "choose_destination",
    "export",
    "cancel_export",
    "read_file",
    "write_file",
    "load_session",
    "save_session",
];
