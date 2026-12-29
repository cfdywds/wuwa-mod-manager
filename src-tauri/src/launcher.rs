use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{ProcessRefreshKind, RefreshKind, System};
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLaunchStatus {
    pub state: String, // "starting" | "waiting" | "running" | "failed"
    pub message: String,
    pub attempt: u32,
    pub max_attempt: u32,
    pub seconds_left: u32,
}

fn is_process_running(target_name: &str) -> bool {
    let mut sys = System::new_with_specifics(
        RefreshKind::new().with_processes(ProcessRefreshKind::new()),
    );
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    sys.processes()
        .values()
        .any(|p| p.name().to_string_lossy().eq_ignore_ascii_case(target_name))
}

#[cfg(target_os = "windows")]
fn kill_xxmi_processes() {
    let mut sys = System::new_with_specifics(
        RefreshKind::new().with_processes(ProcessRefreshKind::new()),
    );
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for p in sys.processes().values() {
        if p.name()
            .to_string_lossy()
            .eq_ignore_ascii_case("XXMI Launcher.exe")
        {
            let _ = p.kill();
        }
    }
}

/// Windows 端按需 UAC 提权启动 XXMI Launcher，主管理器保持普通权限（支持文件拖放）
#[cfg(target_os = "windows")]
fn spawn_launcher_process(launcher_exe: &str) -> AppResult<()> {
    let work_dir = Path::new(launcher_exe)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .unwrap_or_else(|| Path::new("."));

    let escaped_exe = launcher_exe.replace('\'', "''");
    let escaped_dir = work_dir.to_string_lossy().replace('\'', "''");
    let ps_cmd = format!(
        "Start-Process -FilePath '{escaped_exe}' -ArgumentList '--nogui','--xxmi','WWMI' -WorkingDirectory '{escaped_dir}' -Verb RunAs"
    );

    let mut cmd = Command::new("powershell");
    cmd.creation_flags(CREATE_NO_WINDOW);
    let status = cmd
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
        .status()?;

    if !status.success() {
        return Err(AppError::Message(
            "未能拉起 XXMI Launcher（可能取消了 UAC 管理员提权弹窗）".into(),
        ));
    }
    Ok(())
}

/// macOS / Linux（Steam Deck / Proton 等）直接启动配置的脚本或自定义命令
#[cfg(not(target_os = "windows"))]
fn spawn_launcher_process(launcher_cmd: &str) -> AppResult<()> {
    let trimmed = launcher_cmd.trim();
    if trimmed.is_empty() {
        return Err(AppError::Message("请先在「设置」页配置游戏启动脚本或命令".into()));
    }
    if Path::new(trimmed).exists() {
        Command::new(trimmed)
            .spawn()
            .map_err(|e| AppError::Message(format!("启动失败: {e}")))?;
    } else {
        Command::new("sh")
            .arg("-c")
            .arg(trimmed)
            .spawn()
            .map_err(|e| AppError::Message(format!("执行启动命令失败: {e}")))?;
    }
    Ok(())
}

/// 启动游戏并异步守护（Windows 下支持 XXMI 进程监控与超时重试；非 Windows 直接触发自定义命令）
pub fn launch_game_with_watch(
    launcher_exe: String,
    app: AppHandle,
    launching_flag: Arc<AtomicBool>,
) -> AppResult<String> {
    if is_process_running("Client-Win64-Shipping.exe") {
        let _ = app.emit(
            "game-launch-status",
            GameLaunchStatus {
                state: "running".into(),
                message: "游戏已在运行中".into(),
                attempt: 1,
                max_attempt: 2,
                seconds_left: 0,
            },
        );
        return Ok("游戏已在运行中".into());
    }

    if launcher_exe.trim().is_empty() {
        return Err(AppError::Message(
            "尚未配置游戏启动器路径，请先在「设置」页配置".into(),
        ));
    }

    #[cfg(target_os = "windows")]
    if !Path::new(&launcher_exe).exists() {
        return Err(AppError::Message(format!(
            "找不到启动器：{launcher_exe}，请在「设置」页检查路径"
        )));
    }

    if launching_flag.swap(true, Ordering::SeqCst) {
        return Ok("正在启动游戏中，请勿重复点击".into());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let res = spawn_launcher_process(&launcher_exe);
        launching_flag.store(false, Ordering::SeqCst);
        res?;
        let _ = app.emit(
            "game-launch-status",
            GameLaunchStatus {
                state: "running".into(),
                message: "已执行自定义启动命令".into(),
                attempt: 1,
                max_attempt: 1,
                seconds_left: 0,
            },
        );
        return Ok("已执行自定义启动命令".into());
    }

    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn(async move {
            let max_attempt = 2u32;
            for attempt in 1..=max_attempt {
                let _ = app.emit(
                    "game-launch-status",
                    GameLaunchStatus {
                        state: "starting".into(),
                        message: format!(
                            "正在拉起 XXMI Launcher（第 {attempt}/{max_attempt} 次，请在 UAC 窗口点「是」）…"
                        ),
                        attempt,
                        max_attempt,
                        seconds_left: 75,
                    },
                );

                if !is_process_running("XXMI Launcher.exe") {
                    let exe_c = launcher_exe.clone();
                    let spawn_res =
                        tokio::task::spawn_blocking(move || spawn_launcher_process(&exe_c))
                            .await
                            .unwrap_or_else(|e| Err(AppError::Message(e.to_string())));

                    if let Err(e) = spawn_res {
                        let _ = app.emit(
                            "game-launch-status",
                            GameLaunchStatus {
                                state: "failed".into(),
                                message: e.to_string(),
                                attempt,
                                max_attempt,
                                seconds_left: 0,
                            },
                        );
                        launching_flag.store(false, Ordering::SeqCst);
                        return;
                    }
                }

                for left in (1..=75u32).rev() {
                    if is_process_running("Client-Win64-Shipping.exe") {
                        let msg = if attempt > 1 {
                            format!("游戏已启动（第 {attempt} 次尝试成功，Mod 已注入）")
                        } else {
                            "游戏已启动（Mod 已注入）".into()
                        };
                        let _ = app.emit(
                            "game-launch-status",
                            GameLaunchStatus {
                                state: "running".into(),
                                message: msg,
                                attempt,
                                max_attempt,
                                seconds_left: 0,
                            },
                        );
                        launching_flag.store(false, Ordering::SeqCst);
                        return;
                    }
                    let _ = app.emit(
                        "game-launch-status",
                        GameLaunchStatus {
                            state: "waiting".into(),
                            message: format!(
                                "正在等待游戏进程… 剩余 {left}s（第 {attempt}/{max_attempt} 次）"
                            ),
                            attempt,
                            max_attempt,
                            seconds_left: left,
                        },
                    );
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }

                if attempt < max_attempt {
                    kill_xxmi_processes();
                    tokio::time::sleep(Duration::from_millis(600)).await;
                }
            }

            let _ = app.emit(
                "game-launch-status",
                GameLaunchStatus {
                    state: "failed".into(),
                    message: "连续 2 次均未检测到鸣潮游戏进程，请查看 XXMI Launcher Log.txt 排查冲突 Mod"
                        .into(),
                    attempt: max_attempt,
                    max_attempt,
                    seconds_left: 0,
                },
            );
            launching_flag.store(false, Ordering::SeqCst);
        });

        Ok("正在启动游戏…".into())
    }
}
