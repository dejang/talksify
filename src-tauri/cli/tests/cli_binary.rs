#[cfg(test)]
mod cli_integration {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    use tempfile::TempDir;

    struct CliEnv {
        dir: TempDir,
        recordings: PathBuf,
        replay_path: PathBuf,
    }

    impl CliEnv {
        fn new() -> Self {
            let dir = TempDir::new().unwrap();
            let recordings = dir.path().join("recordings");
            fs::create_dir(&recordings).unwrap();
            fs::write(recordings.join("sample.wav"), b"not-played").unwrap();
            fs::write(recordings.join("sample.txt"), "Hello world.").unwrap();

            let replay_path = dir.path().join("existing.json");
            fs::write(
                &replay_path,
                r#"[{"file":"sample.wav","duration_secs":3.0,"expected":"Hello world.","raw":"hello world."}]"#,
            )
            .unwrap();

            Self {
                dir,
                recordings,
                replay_path,
            }
        }

        fn command() -> Command {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_talksify-cli"));
            cmd.env_remove("RUST_LOG");
            cmd.env("RUST_LOG_STYLE", "never");
            cmd
        }

        fn run_replay_file(&self, models_dir: &Path) -> Output {
            Self::command()
                .arg("--replay")
                .arg(&self.replay_path)
                .arg("--models")
                .arg(models_dir)
                .output()
                .unwrap()
        }

        fn assert_single_error(mode: &str, output: &Output) {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                !output.status.success(),
                "expected {mode} failure: {stderr}"
            );
            assert!(
                !stderr.contains("failed to load STT model"),
                "expected LLM startup error before STT load in {mode} mode: {stderr}"
            );
            assert_eq!(
                stderr.matches("invalid GGUF magic").count(),
                1,
                "expected one corrupt model error in {mode} mode: {stderr}"
            );
            assert!(
                !stderr.contains(" ERROR "),
                "duplicate error log in {mode} mode: {stderr}"
            );
        }

        fn assert_strict_startup_fails(&self, models_dir: &Path) {
            let folder_output = Self::command()
                .arg(&self.recordings)
                .arg("--models")
                .arg(models_dir)
                .output()
                .unwrap();
            Self::assert_single_error("folder", &folder_output);

            let out_dir = TempDir::new_in(self.dir.path()).unwrap();
            let dump_path = out_dir.path().join("raw.json");
            let dump_output = Self::command()
                .arg(&self.recordings)
                .arg("--dump-raw")
                .arg(&dump_path)
                .arg("--models")
                .arg(models_dir)
                .output()
                .unwrap();
            Self::assert_single_error("dump", &dump_output);
            assert!(!dump_path.exists(), "failed dump must not publish output");
            assert_eq!(
                fs::read_dir(out_dir.path()).unwrap().count(),
                0,
                "failed dump must not leave staging files behind"
            );

            Self::assert_single_error("replay", &self.run_replay_file(models_dir));
        }

        fn assert_replay_succeeds(&self, case_name: &str, models_dir: &Path) {
            let output = self.run_replay_file(models_dir);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "[{case_name}] expected exit 0, got {:?}\nstderr:\n{stderr}",
                output.status
            );
            assert_eq!(
                stderr.matches("basic cleanup only").count(),
                1,
                "[{case_name}] expected single LLM-unavailable warning, got:\n{stderr}"
            );
        }
    }

    #[test]
    fn cli_binary_enforces_strict_model_startup_and_fallback_baselines() {
        let env = CliEnv::new();

        let invalid_models = env.dir.path().join("invalid-models");
        let llm = invalid_models.join("qwen-0.6b");
        fs::create_dir_all(&llm).unwrap();
        fs::write(llm.join("model.gguf"), b"not-a-valid-gguf").unwrap();
        env.assert_strict_startup_fails(&invalid_models);

        let empty_qwen = env.dir.path().join("empty-qwen");
        fs::create_dir_all(empty_qwen.join("qwen-0.6b")).unwrap();
        let no_qwen = env.dir.path().join("no-qwen");
        fs::create_dir(&no_qwen).unwrap();
        for (case_name, models_dir) in [
            ("empty-qwen", empty_qwen),
            ("no-qwen", no_qwen),
            ("absent-nested", env.dir.path().join("absent/models")),
        ] {
            env.assert_replay_succeeds(case_name, &models_dir);
        }
    }

    #[test]
    fn cli_binary_quotes_commas_and_escapes_newlines_in_replay_report() {
        let dir = TempDir::new().unwrap();
        let models_dir = dir.path().join("empty-models");
        fs::create_dir(&models_dir).unwrap();

        let two_files_json = dir.path().join("two.json");
        fs::write(
            &two_files_json,
            r#"[
              {"file":"a.wav","duration_secs":3.0,"expected":"hello world","raw":"hello world"},
              {"file":"b.wav","duration_secs":4.0,"expected":"hello world","raw":"hello world"}
            ]"#,
        )
        .unwrap();

        let comma_and_newline_json = dir.path().join("tricky.json");
        fs::write(
            &comma_and_newline_json,
            r#"[
              {"file":"a.wav, b.wav","duration_secs":3.0,"expected":"hello world","raw":"hello world"},
              {"file":"line1\nline2.wav","duration_secs":4.0,"expected":"hello world","raw":"hello world"}
            ]"#,
        )
        .unwrap();

        let two_out = CliEnv::command()
            .arg("--replay")
            .arg(&two_files_json)
            .arg("--models")
            .arg(&models_dir)
            .output()
            .unwrap();
        assert!(two_out.status.success());
        let two_stderr = String::from_utf8_lossy(&two_out.stderr);
        assert!(
            two_stderr.contains(r#"exact worse      "a.wav", "b.wav""#),
            "unexpected stderr:\n{two_stderr}"
        );

        let tricky_out = CliEnv::command()
            .arg("--replay")
            .arg(&comma_and_newline_json)
            .arg("--models")
            .arg(&models_dir)
            .output()
            .unwrap();
        assert!(tricky_out.status.success());
        let tricky_stderr = String::from_utf8_lossy(&tricky_out.stderr);
        assert!(
            tricky_stderr.contains(r#""line1\nline2.wav"  (4.0 s)"#),
            "per-file header must stay single-line and quoted:\n{tricky_stderr}"
        );
        assert!(
            tricky_stderr.contains(r#"exact worse      "a.wav, b.wav", "line1\nline2.wav""#),
            "exact worse must distinguish comma filename and escape newline:\n{tricky_stderr}"
        );
        assert!(
            !tricky_stderr
                .lines()
                .any(|line| line.starts_with("line2.wav")),
            "newline filename split across stderr lines:\n{tricky_stderr}"
        );
    }
}
