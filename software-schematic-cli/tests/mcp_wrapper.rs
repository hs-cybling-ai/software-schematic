use software_schematic_cli::init_project;
use std::{
    fs,
    process::{Command, Stdio},
};
use tempfile::tempdir;

#[cfg(unix)]
#[test]
fn ssw_starts_one_detached_project_service_for_all_threads() {
    let directory = tempdir().unwrap();
    let layout = init_project(directory.path()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_ss"), layout.tool.join("bin/ss")).unwrap();
    let wrapper = directory.path().join("ssw");
    let first = Command::new(&wrapper).arg("--no-open").output().unwrap();
    let first_discovery = fs::read(layout.tool.join("run/daemon.json"));
    let second = Command::new(&wrapper).arg("--no-open").output().unwrap();
    let second_discovery = fs::read(layout.tool.join("run/daemon.json"));
    let stopped = Command::new(&wrapper).arg("stop").output().unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(
        stopped.status.success(),
        "{}",
        String::from_utf8_lossy(&stopped.stderr)
    );
    // The launcher returned while its child remained discoverable; the second
    // launch reuses exactly the same process and generation.
    assert_eq!(first_discovery.unwrap(), second_discovery.unwrap());
    assert!(String::from_utf8_lossy(&first.stdout).contains("Native MCP: http://127.0.0.1:"));
    let config = fs::read_to_string(directory.path().join(".codex/config.toml")).unwrap();
    assert!(!config.contains("command ="));
    assert!(config.contains("default_tools_approval_mode = \"auto\""));
}

#[cfg(unix)]
#[test]
fn pinned_wrapper_binds_mcp_to_its_project_from_another_working_directory() {
    let project_parent = tempdir().unwrap();
    let project = project_parent.path().join("Bound Project");
    let layout = init_project(&project).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_ss"), layout.tool.join("bin/ss")).unwrap();
    let elsewhere = tempdir().unwrap();
    let output = Command::new(project.join("ssw"))
        .arg("mcp")
        .current_dir(elsewhere.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("project=Bound Project"), "{stderr}");
    assert!(!stderr.contains(&elsewhere.path().display().to_string()));
    let project_id = fs::read_to_string(layout.tool.join("project-id")).unwrap();
    assert!(!project_id.trim().is_empty());
}

#[test]
fn mcp_rejects_an_ambient_uninitialized_directory() {
    let directory = tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ss"))
        .args(["mcp", "--project"])
        .arg(directory.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("project has no confined schematics directory")
    );
}
