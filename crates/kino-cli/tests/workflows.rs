use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("kino-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn kino(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kino"));
        cmd.current_dir(&self.0);
        cmd
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn init_creates_editable_projects_and_preserves_existing_work() {
    let dir = Workspace::new("init");
    for template in ["captions", "motion-graphics", "product-demo"] {
        let result = dir.kino().args(["init", template]).output().unwrap();
        assert!(result.status.success(), "{result:?}");
        let project = dir.0.join(template);
        let scene = project.join("scene.kino.json");
        if template == "product-demo" {
            assert!(project.join("app.html").is_file() && project.join("capture.json").is_file());
            kino_core::parse_scene(&fs::read_to_string(&scene).unwrap()).unwrap();
        } else {
            let check = dir
                .kino()
                .args(["check", "--no-uf"])
                .arg(&scene)
                .output()
                .unwrap();
            assert!(check.status.success(), "{check:?}");
        }
        fs::write(&scene, "edited").unwrap();
        assert!(
            !dir.kino()
                .args(["init", template])
                .output()
                .unwrap()
                .status
                .success()
        );
        assert_eq!(fs::read_to_string(&scene).unwrap(), "edited");
    }
}

#[cfg(unix)]
#[test]
fn backend_failure_does_not_validate_or_publish_an_old_video() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Workspace::new("failure");
    let backend = dir.0.join("uf");
    fs::write(
        &backend,
        "#!/bin/sh\nif [ \"$1\" = check ]; then exit 1; fi\nexit 134\n",
    )
    .unwrap();
    fs::set_permissions(&backend, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        dir.0.join("scene.json"),
        include_str!("../../kino-core/src/guide/basic.kino.json"),
    )
    .unwrap();
    let run = |args: &[&str]| {
        dir.kino()
            .env("KINO_UF_BIN", &backend)
            .args(args)
            .output()
            .unwrap()
    };
    let check = run(&["check", "scene.json", "--json"]);
    assert!(!check.status.success());
    let report: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert!(report["errors"].as_u64().unwrap() > 0);
    let out = dir.0.join("final.mp4");
    fs::write(&out, [1; 2048]).unwrap();
    assert!(
        !run(&["render", "scene.json", "-o", "final.mp4"])
            .status
            .success()
    );
    assert_eq!(fs::read(out).unwrap(), [1; 2048]);
    assert!(!dir.0.join(".kino/history.jsonl").exists());
}

#[test]
#[ignore = "requires Playwright, Chromium and FFmpeg"]
fn click_times_match_encoded_frames_after_extra_snapshots() {
    let dir = Workspace::new("clicks");
    fs::write(dir.0.join("app.html"), r#"<body style="background:black" onmousedown="document.body.style.background='white'" onmouseup="document.body.style.background='black'"></body>"#).unwrap();
    let click = json!({"action":"click","pos":[80,40],"move_ms":50,"hold_ms":50});
    let spec = json!({
        "url":"app.html","viewport":[160,90],"scale":1,
        "clips":[{"name":"demo","mode":"step","fps":60,"settle_ms":50,"tail_ms":50,
            "steps":[click,{"action":"wait_for","selector":"body"},click,click]}]
    });
    fs::write(dir.0.join("capture.json"), spec.to_string()).unwrap();
    let capture = dir
        .kino()
        .args(["capture", "capture.json"])
        .output()
        .unwrap();
    assert!(capture.status.success(), "{capture:?}");
    let events: Value =
        serde_json::from_slice(&fs::read(dir.0.join("captures/events.json")).unwrap()).unwrap();
    let frames = Command::new("ffmpeg")
        .current_dir(&dir.0)
        .args([
            "-loglevel",
            "error",
            "-i",
            "captures/demo.mp4",
            "-vf",
            "scale=1:1,format=gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap();
    assert!(frames.status.success());
    let onsets: Vec<_> = frames
        .stdout
        .windows(2)
        .enumerate()
        .filter_map(|(i, pixels)| (pixels[0] < 128 && pixels[1] > 128).then_some(i + 1))
        .collect();
    let clicks: Vec<_> = events["clips"]["demo"]["clicks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|click| (click["t"].as_f64().unwrap() * 60.0).round() as usize)
        .collect();
    assert_eq!(clicks.len(), 3);
    assert_eq!(onsets, clicks);
}
