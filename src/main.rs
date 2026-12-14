#![windows_subsystem = "windows"]

mod config;
#[cfg(debug_assertions)]
mod demo;
mod diag;
mod engine;
mod guard;
mod hw;
mod lights;
mod slow;
mod ui;
mod win;

use std::sync::atomic::Ordering;
use win::UiMsg;

fn main() {
    win::harden();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let value = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();

    if let Some(pid) = value("--watchdog").and_then(|p| p.parse().ok()) {
        return guard::watchdog(pid);
    }
    if has("--lights") {
        return lights::child::run();
    }
    if has("--diag") {
        return diag::run(&value("--diag").unwrap_or_else(|| "brisa-diag.txt".into()));
    }
    // Solo al compilar sin --release: una copia de pruebas que convive con la Brisa en uso.
    let sandbox = cfg!(debug_assertions) && has("--prueba");
    if !sandbox && win::focus_running_instance() {
        return;
    }
    // Controlar ventiladores exige administrador. Si se rechaza, la app sigue como monitor.
    if !win::is_admin() && !has("--no-admin") && win::relaunch_as_admin(&args.join(" ")) {
        return;
    }

    if !sandbox && !win::claim_single_instance() {
        win::focus_running_instance();
        return;
    }

    let cfg = config::Config::load();
    if cfg.autostart.is_some() && win::is_admin() {
        win::refresh_installed_copy();
    }

    let sh = engine::start(cfg, sandbox && has("--demo"));
    let (tx, rx) = std::sync::mpsc::channel();
    win::spawn_tray(sh.clone(), tx);
    if !sandbox {
        lights::start(sh.clone());
    }

    let mut show = !has("--hidden");
    loop {
        if show {
            sh.visible.store(true, Ordering::Relaxed);
            sh.send(engine::Cmd::Wake);
            let shown = ui::run(sh.clone());
            sh.visible.store(false, Ordering::Relaxed);
            win::window_closed();
            // Pulsaciones repetidas en la bandeja no deben reabrir una ventana recién cerrada.
            while let Ok(m) = rx.try_recv() {
                if matches!(m, UiMsg::Quit) {
                    win::QUITTING.store(true, Ordering::Release);
                }
            }
            if !shown {
                win::error_box("No se pudo abrir la ventana. Brisa sigue en la bandeja controlando los ventiladores.");
            } else if win::QUITTING.load(Ordering::Acquire) || !sh.config().close_to_tray {
                break;
            }
            // Sin ventana no queda contexto gráfico ni interfaz en memoria: solo motor y bandeja.
            win::trim_memory();
        }
        match win::wait(&rx) {
            Some(UiMsg::Show) => show = true,
            Some(UiMsg::Quit) | None => break,
        }
    }
    sh.quit();
    win::remove_tray();
    if win::RELAUNCH.load(Ordering::Acquire) && !win::relaunch_as_admin("") {
        // Rechazó el permiso: se vuelve a abrir como monitor.
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--no-admin").spawn();
        }
    }
}
