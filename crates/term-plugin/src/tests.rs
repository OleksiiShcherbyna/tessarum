//! Tests of the plugin host.
use super::*;

fn manifest(perms: &[&str]) -> Manifest {
    Manifest {
        id: "demo".into(),
        name: "Demo".into(),
        version: "1".into(),
        entry: "plugin.wasm".into(),
        permissions: perms.iter().map(|s| s.to_string()).collect(),
    }
}

fn wasm(wat_text: &str) -> Vec<u8> {
    wat::parse_str(wat_text).expect("valid wat")
}

/// A plugin with two commands: `hello` types text and notifies; `spin` never ends; `crash` traps.
const DEMO: &str = r#"
(module
  (import "tessarum" "register_command" (func $reg (param i32 i32 i32 i32)))
  (import "tessarum" "send_text" (func $send (param i32 i32) (result i32)))
  (import "tessarum" "notify" (func $notify (param i32 i32) (result i32)))
  (import "tessarum" "log" (func $log (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "hello")
  (data (i32.const 8) "Say hello")
  (data (i32.const 24) "spin")
  (data (i32.const 32) "Never ends")
  (data (i32.const 48) "crash")
  (data (i32.const 56) "Falls over")
  (data (i32.const 80) "echo hi\n")
  (data (i32.const 96) "done")
  (global $next (mut i32) (i32.const 1024))
  (func (export "alloc") (param $n i32) (result i32)
    (local $p i32)
    (local.set $p (global.get $next))
    (global.set $next (i32.add (global.get $next) (local.get $n)))
    (local.get $p))
  (func (export "init")
    (call $reg (i32.const 0) (i32.const 5) (i32.const 8) (i32.const 9))
    (call $reg (i32.const 24) (i32.const 4) (i32.const 32) (i32.const 10))
    (call $reg (i32.const 48) (i32.const 5) (i32.const 56) (i32.const 10)))
  (func (export "on_command") (param $ptr i32) (param $len i32)
    ;; the first byte tells the commands apart: h(104) s(115) c(99)
    (if (i32.eq (i32.load8_u (local.get $ptr)) (i32.const 104))
      (then
        (drop (call $send (i32.const 80) (i32.const 8)))
        (drop (call $notify (i32.const 96) (i32.const 4)))
        (call $log (i32.const 96) (i32.const 4))))
    (if (i32.eq (i32.load8_u (local.get $ptr)) (i32.const 115))
      (then (loop $l (br $l))))
    (if (i32.eq (i32.load8_u (local.get $ptr)) (i32.const 99))
      (then unreachable))))
"#;

#[test]
fn a_plugin_registers_commands_and_acts_within_its_permissions() {
    let mut p = Plugin::from_bytes(
        manifest(&["terminal.write", "notify"]),
        &wasm(DEMO),
        &["terminal.write".into(), "notify".into()],
    )
    .expect("load");
    let titles: Vec<_> = p
        .commands()
        .iter()
        .map(|c| (c.id.as_str(), c.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [
            ("hello", "Say hello"),
            ("spin", "Never ends"),
            ("crash", "Falls over")
        ]
    );
    let effects = p.invoke("hello").expect("invoke");
    assert_eq!(
        effects,
        [
            Effect::SendText("echo hi\n".into()),
            Effect::Notify("done".into()),
            Effect::Log("done".into())
        ]
    );
    // Effects are handed over once.
    assert!(p.invoke("hello").expect("invoke").len() == 3);
}

#[test]
fn nothing_is_allowed_until_the_user_grants_it() {
    // Asked for in the manifest but not granted: refused, silently, with a result code.
    let mut p = Plugin::from_bytes(manifest(&["terminal.write", "notify"]), &wasm(DEMO), &[])
        .expect("load");
    assert!(p.granted().is_empty());
    assert_eq!(
        p.invoke("hello").expect("invoke"),
        [Effect::Log("done".into())]
    );
    // Granted but never asked for in the manifest: also nothing.
    let mut q =
        Plugin::from_bytes(manifest(&[]), &wasm(DEMO), &["terminal.write".into()]).expect("load");
    assert!(q.granted().is_empty());
    assert_eq!(q.invoke("hello").expect("invoke").len(), 1);
    // Only the permission that is both asked for and granted works.
    let mut r = Plugin::from_bytes(
        manifest(&["notify", "terminal.write"]),
        &wasm(DEMO),
        &["notify".into()],
    )
    .expect("load");
    assert_eq!(r.granted(), ["notify"]);
    assert_eq!(
        r.invoke("hello").expect("invoke"),
        [Effect::Notify("done".into()), Effect::Log("done".into())]
    );
}

#[test]
fn one_call_cannot_leave_an_endless_pile_of_texts() {
    let flood = wasm(
        r#"(module
          (import "tessarum" "send_text" (func $send (param i32 i32) (result i32)))
          (import "tessarum" "register_command" (func $reg (param i32 i32 i32 i32)))
          (memory (export "memory") 1)
          (data (i32.const 0) "x")
          (func (export "alloc") (param i32) (result i32) (i32.const 8))
          (func (export "init") (call $reg (i32.const 0) (i32.const 1) (i32.const 0) (i32.const 1)))
          (func (export "on_command") (param i32 i32)
            (local $i i32)
            (loop $l
              (drop (call $send (i32.const 0) (i32.const 1)))
              (local.set $i (i32.add (local.get $i) (i32.const 1)))
              (br_if $l (i32.lt_u (local.get $i) (i32.const 10000))))))"#,
    );
    let mut p = Plugin::from_bytes(
        manifest(&["terminal.write"]),
        &flood,
        &["terminal.write".into()],
    )
    .expect("load");
    assert_eq!(p.invoke("x").expect("invoke").len(), MAX_EFFECTS);
}

#[test]
fn an_endless_loop_is_stopped_and_the_plugin_keeps_working_afterwards() {
    let mut p = Plugin::from_bytes(manifest(&[]), &wasm(DEMO), &[]).expect("load");
    let started = std::time::Instant::now();
    let err = p.invoke("spin").expect_err("must be stopped");
    assert!(matches!(err, Error::Trap { .. }), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    // A fresh allowance for the next call.
    assert!(p.invoke("hello").is_ok());
}

#[test]
fn a_crash_is_an_error_not_a_panic() {
    let mut p = Plugin::from_bytes(manifest(&[]), &wasm(DEMO), &[]).expect("load");
    assert!(matches!(p.invoke("crash"), Err(Error::Trap { .. })));
    assert!(matches!(p.invoke("nope"), Err(Error::NoCommand { .. })));
}

#[test]
fn plugins_that_do_not_fit_the_interface_are_refused_with_a_reason() {
    let no_exports = wasm("(module (memory (export \"memory\") 1))");
    let err = Plugin::from_bytes(manifest(&[]), &no_exports, &[])
        .err()
        .expect("error");
    assert!(err.to_string().contains("alloc"), "{err}");
    // Importing anything outside the offered functions (such as the filesystem) cannot start.
    let nosy = wasm(
        r#"(module
             (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
             (memory (export "memory") 1)
             (func (export "alloc") (param i32) (result i32) (i32.const 0))
             (func (export "on_command") (param i32 i32)))"#,
    );
    let err = Plugin::from_bytes(manifest(&[]), &nosy, &[])
        .err()
        .expect("error");
    assert!(err.to_string().contains("cannot start"), "{err}");
    assert!(Plugin::from_bytes(manifest(&[]), b"not wasm", &[]).is_err());
}

#[test]
fn memory_is_capped() {
    // Asks for 1000 pages (64 MB) up front: over the 16 MB limit.
    let hog = wasm(
        r#"(module
             (memory (export "memory") 1000)
             (func (export "alloc") (param i32) (result i32) (i32.const 0))
             (func (export "on_command") (param i32 i32)))"#,
    );
    assert!(Plugin::from_bytes(manifest(&[]), &hog, &[]).is_err());
}

#[test]
fn manifests_are_checked() {
    let ok = Manifest::parse(
        "id = \"my-plugin\"\nname = \"Mine\"\nversion = \"0.1\"\npermissions = [\"notify\"]",
    )
    .expect("ok");
    assert_eq!(
        (ok.entry.as_str(), ok.permissions.len()),
        ("plugin.wasm", 1)
    );
    for bad in [
        "id = \"Bad Id\"\nname = \"x\"\nversion = \"1\"",
        "id = \"a\"\nname = \"x\"\nversion = \"1\"\npermissions = [\"root\"]",
        "id = \"a\"\nname = \"x\"\nversion = \"1\"\nentry = \"../evil.wasm\"",
        "id = \"a\"\nname = \"x\"",
        "id = \"a\"\nname = \"x\"\nversion = \"1\"\nextra = 1",
    ] {
        assert!(Manifest::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn plugins_are_found_in_folders_and_bad_ones_are_reported() {
    let dir = tempfile::tempdir().expect("dir");
    let good = dir.path().join("good");
    std::fs::create_dir_all(&good).expect("mkdir");
    std::fs::write(
        good.join("plugin.toml"),
        "id = \"demo\"\nname = \"Demo\"\nversion = \"1\"\npermissions = [\"notify\"]",
    )
    .expect("write");
    std::fs::write(good.join("plugin.wasm"), wasm(DEMO)).expect("write");
    let broken = dir.path().join("broken");
    std::fs::create_dir_all(&broken).expect("mkdir");
    std::fs::write(
        broken.join("plugin.toml"),
        "id = \"broken\"\nname = \"B\"\nversion = \"1\"",
    )
    .expect("write");
    std::fs::write(broken.join("plugin.wasm"), b"garbage").expect("write");
    std::fs::create_dir_all(dir.path().join("not-a-plugin")).expect("mkdir");
    let (plugins, problems) = load_all(dir.path(), |id| {
        if id == "demo" {
            vec!["notify".into()]
        } else {
            vec![]
        }
    });
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].granted(), ["notify"]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("broken"));
}
