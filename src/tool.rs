use std::path::PathBuf;
use std::process::Command;

use crate::i18n;
use crate::interactive::{self, InteractiveExit};
use crate::win;

fn owner_label(target_owner: &str) -> String {
    match target_owner {
        "Everyone" => "Everyone".to_string(),
        _ => {
            let label = i18n::msg("jurisdiction_label_current_user");
            if label.is_empty() {
                "Current User".to_string()
            } else {
                label.to_string()
            }
        }
    }
}

fn run_process(program: &str, args: &[&str], cwd: &PathBuf) -> Result<std::process::Output, String> {
    Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|err| err.to_string())
}

fn run_jurisdiction(target_owner: &str) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    if !win::is_admin() {
        println!();
        println!("{}", i18n::msg("jurisdiction_no_admin"));
        println!("{}", i18n::msg("jurisdiction_admin_hint"));
        println!();
        return 1;
    }

    let label = owner_label(target_owner);
    println!();
    println!(
        "{}",
        i18n::fmt(
            "jurisdiction_running",
            &[("target", &label), ("path", &cwd.display().to_string())],
        )
    );

    println!("{}", i18n::msg("jurisdiction_takeown_running"));
    match run_process("takeown", &["/F", ".", "/R", "/D", "Y"], &cwd) {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let error = if stderr.trim().is_empty() {
                "takeown failed"
            } else {
                stderr.trim()
            };
            println!("{}", i18n::fmt("jurisdiction_failed", &[("error", error)]));
            return 1;
        }
        Err(err) if err.contains("not found") || err.contains("找不到") => {
            println!("{}", i18n::msg("jurisdiction_no_takeown"));
            return 1;
        }
        Err(err) => {
            println!("{}", i18n::fmt("jurisdiction_failed", &[("error", &err)]));
            return 1;
        }
    }

    if target_owner == "Everyone" {
        println!("{}", i18n::msg("jurisdiction_setowner_running"));
        match run_process("icacls", &[".", "/setowner", "Everyone", "/T", "/Q"], &cwd) {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let error = if stderr.trim().is_empty() {
                    "icacls /setowner failed"
                } else {
                    stderr.trim()
                };
                println!("{}", i18n::fmt("jurisdiction_failed", &[("error", error)]));
                return 1;
            }
            Err(err) if err.contains("not found") || err.contains("找不到") => {
                println!("{}", i18n::msg("jurisdiction_no_icacls"));
                return 1;
            }
            Err(err) => {
                println!("{}", i18n::fmt("jurisdiction_failed", &[("error", &err)]));
                return 1;
            }
        }
        println!("{}", i18n::msg("jurisdiction_setowner_done"));
    }

    println!("{}", i18n::msg("jurisdiction_done"));
    println!();
    0
}

fn handle_jurisdiction(args: &[String]) -> i32 {
    if let Some(target) = args.first() {
        if target == "current_user" || target == "Everyone" {
            return run_jurisdiction(target);
        }
        println!("{}", i18n::msg("jurisdiction_usage"));
        return 1;
    }

    let owner = match interactive::select_option(
        i18n::msg("jurisdiction_select_owner"),
        i18n::msg("interactive_hint"),
        &[
            (
                "current_user".to_string(),
                i18n::msg("jurisdiction_owner_current_user").to_string(),
            ),
            (
                "Everyone".to_string(),
                i18n::msg("jurisdiction_owner_everyone").to_string(),
            ),
        ],
        None,
    ) {
        Ok(owner) => owner,
        Err(InteractiveExit) => return 0,
    };

    let Some(owner) = owner else {
        return 0;
    };

    let label = owner_label(&owner);
    let cwd = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .display()
        .to_string();
    let confirm_message = i18n::fmt(
        "jurisdiction_confirm",
        &[("path", &cwd), ("target", &label)],
    );

    let confirmed = match interactive::select_option(
        &confirm_message,
        i18n::msg("interactive_hint"),
        &[
            (
                "yes".to_string(),
                i18n::msg("jurisdiction_confirm_yes").to_string(),
            ),
            (
                "no".to_string(),
                i18n::msg("jurisdiction_confirm_no").to_string(),
            ),
        ],
        None,
    ) {
        Ok(confirmed) => confirmed,
        Err(InteractiveExit) => return 0,
    };

    if confirmed.as_deref() != Some("yes") {
        println!("{}", i18n::msg("jurisdiction_cancelled"));
        return 0;
    }

    run_jurisdiction(&owner)
}

pub fn handle_tool_command(args: &[String]) -> i32 {
    let mut args = args.to_vec();

    if args.is_empty() {
        let tool = match interactive::select_option(
            i18n::msg("tool_title"),
            i18n::msg("interactive_hint"),
            &[(
                "jurisdiction".to_string(),
                i18n::msg("tool_desc_jurisdiction").to_string(),
            )],
            None,
        ) {
            Ok(tool) => tool,
            Err(InteractiveExit) => return 0,
        };

        let Some(tool) = tool else {
            return 0;
        };
        args.push(tool);
    }

    let tool_name = &args[0];
    if tool_name == "jurisdiction" {
        return handle_jurisdiction(&args[1..]);
    }

    println!(
        "{}",
        i18n::fmt("tool_unknown", &[("tool", tool_name.as_str())])
    );
    1
}
