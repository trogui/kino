use anyhow::{Context, Result, bail};
use std::fs;
use std::path::Path;

pub fn create_project(template: &str, dir: &Path, render: bool) -> Result<String> {
    let mut files = Vec::new();
    let captions;
    let (scene, guidance) = match template {
        "product-demo" => {
            files.push((
                "app.html",
                include_str!("../../../examples/product_demo/app.html"),
            ));
            files.push((
                "capture.json",
                include_str!("../../../examples/product_demo/capture.json"),
            ));
            (
                include_str!("../../../examples/product_demo/demo.kino.json"),
                "Edit the local app in `app.html` and the steps in `capture.json`. Repeat the capture after either file changes. Capture requires Node.js, Playwright, Chromium and FFmpeg.",
            )
        }
        "motion-graphics" => (
            include_str!("../../kino-core/src/guide/basic.kino.json"),
            "Edit the chart data in the repeat items and the colors in `vars`.",
        ),
        "captions" => {
            // The schema example also demonstrates mixing an external music track.
            let mut scene: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(include_str!("../../kino-core/src/guide/captions.kino.json"))?;
            scene.remove("mix");
            scene.remove("audio");
            captions = serde_json::to_string_pretty(&scene)? + "\n";
            (
                captions.as_str(),
                "Edit the words and their start and end times in `hud`. Times use seconds. This example is silent.",
            )
        }
        _ => bail!("expected product-demo, motion-graphics or captions"),
    };
    let mut steps: Vec<&[&str]> = Vec::new();
    if template == "product-demo" {
        steps.push(&["capture", "capture.json"]);
    }
    steps.push(&["check", "scene.kino.json"]);
    steps.push(&[
        "sheet",
        "scene.kino.json",
        "--review",
        "auto",
        "-o",
        "review.png",
    ]);
    steps.push(&["render", "scene.kino.json", "-o", "video.mp4"]);
    let commands = steps
        .iter()
        .map(|args| format!("kino {}", args.join(" ")))
        .collect::<Vec<_>>()
        .join("\n");
    let readme = format!(
        "# Kino {template}\n\n{guidance}\n\nRun these commands in the project directory.\n\n```sh\n{commands}\n```\n"
    );
    files.push(("scene.kino.json", scene));
    files.push(("README.md", &readme));

    // Reserve the entire directory before writing any file.
    fs::create_dir(dir)
        .with_context(|| format!("cannot create {}. Choose a new directory", dir.display()))?;
    for (name, contents) in files {
        fs::write(dir.join(name), contents).with_context(|| format!("cannot write {name}"))?;
    }
    if render {
        let kino = std::env::current_exe()?;
        for args in steps {
            let status = std::process::Command::new(&kino)
                .current_dir(dir)
                .args(args)
                .status()?;
            if !status.success() {
                bail!(
                    "kino {} failed. The project is in {}",
                    args[0],
                    dir.display()
                );
            }
        }
        return Ok(format!("Created {}", dir.join("video.mp4").display()));
    }
    Ok(format!(
        "Created {}. Run these commands in that directory.\n{commands}",
        dir.display()
    ))
}
