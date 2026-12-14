//! Integración con Windows: permisos, instancia única, bandeja del sistema y arranque automático.

use crate::config::Profile;
use crate::engine::Shared;
use crate::hw::wide;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub enum UiMsg {
    Show,
    Quit,
}

/// Ventana principal abierta en este momento (0 = ninguna, la app vive en la bandeja).
static MAIN: AtomicIsize = AtomicIsize::new(0);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
pub static QUITTING: AtomicBool = AtomicBool::new(false);
/// Al cerrar, volver a abrir como administrador.
pub static RELAUNCH: AtomicBool = AtomicBool::new(false);

const TRAY_CLASS: &str = "BrisaTray";
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW: u32 = WM_APP + 2;
const WM_REMOVE: u32 = WM_APP + 3;
const ID_OPEN: usize = 1;
const ID_QUIT: usize = 2;
const ID_PROFILE: usize = 10;

pub const PROFILES: [(Profile, &str); 6] = [
    (Profile::Bios, "BIOS"),
    (Profile::Quiet, "Silencio"),
    (Profile::Balanced, "Equilibrio"),
    (Profile::Turbo, "Turbo"),
    (Profile::Max, "Máximo"),
    (Profile::Custom, "Mío"),
];

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Vuelve a abrir la app como administrador. `false` si el usuario rechaza el aviso de Windows.
pub fn relaunch_as_admin(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("runas").as_ptr(),
            wide(&exe.to_string_lossy()).as_ptr(),
            wide(args).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    r as isize > 32
}

pub fn open(target: &str) {
    // A través del explorador ya abierto: así el navegador no hereda los permisos de administrador.
    let mut b = [0u16; 260];
    unsafe { windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(b.as_mut_ptr(), 260) };
    let exe = format!(r"{}\explorer.exe", crate::hw::from_wide(&b));
    let _ = std::process::Command::new(exe).arg(target).spawn();
}

pub fn error_box(msg: &str) {
    unsafe { MessageBoxW(null_mut(), wide(msg).as_ptr(), wide("Brisa").as_ptr(), MB_OK | MB_ICONERROR) };
}

/// Ajustes del proceso que deben hacerse antes que nada.
pub fn harden() {
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
    unsafe {
        // Sin diálogos de «inserte un disco» que detengan el programa.
        SetErrorMode(SEM_FAILCRITICALERRORS);
    }
}

/// Espera un mensaje de la bandeja sin dejar de atender a Windows. El hilo principal conserva una
/// ventana oculta de winit, y si no respondiera bloquearía el apagado del equipo.
pub fn wait(rx: &Receiver<UiMsg>) -> Option<UiMsg> {
    use windows_sys::Win32::System::Threading::{GetCurrentThreadId, INFINITE};
    MAIN_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    loop {
        unsafe {
            let mut m = std::mem::zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        match rx.try_recv() {
            Ok(x) => return Some(x),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) => {}
        }
        unsafe { MsgWaitForMultipleObjectsEx(0, null(), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}

fn send(t: &Tray, m: UiMsg) {
    let _ = t.tx.send(m);
    let id = MAIN_THREAD.load(Ordering::Acquire);
    if id != 0 {
        unsafe { PostThreadMessageW(id, WM_NULL, 0, 0) };
    }
}

/// Reserva el puesto de «única Brisa» en todo el equipo mientras dure el proceso.
/// Espera un poco por si la anterior se está cerrando (al reabrir como administrador).
pub fn claim_single_instance() -> bool {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name = wide("Global\\Brisa.Instancia");
    for _ in 0..25 {
        let h = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if !h.is_null() && !taken {
            return true; // el handle se queda abierto a propósito hasta que el proceso termine
        }
        if !h.is_null() {
            unsafe { CloseHandle(h) };
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    false
}

/// Si ya hay una Brisa abierta, la trae al frente.
pub fn focus_running_instance() -> bool {
    unsafe {
        let h = FindWindowW(wide(TRAY_CLASS).as_ptr(), null());
        if h.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        AllowSetForegroundWindow(pid);
        PostMessageW(h, WM_SHOW, 0, 0);
        true
    }
}

/// Pide a Windows que recupere la memoria que ya no se usa (al pasar a la bandeja).
pub fn trim_memory() {
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

/// Registra la ventana y funde la barra de título con el fondo de la app.
pub fn adopt_window(h: HWND, caption: [u8; 3], text: [u8; 3]) {
    unsafe {
        MAIN.store(h as isize, Ordering::Release);
        let set = |attr: u32, v: u32| DwmSetWindowAttribute(h, attr, (&raw const v).cast(), 4);
        let rgb = |c: [u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
        set(20, 1); // modo oscuro inmersivo
        set(34, rgb(caption)); // borde
        set(35, rgb(caption)); // barra de título
        set(36, rgb(text));
        // Icono del propio ejecutable en la barra de título y la de tareas.
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let s = GetSystemMetrics(metric);
            let i = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, s, s, LR_SHARED);
            SendMessageW(h, WM_SETICON, kind as usize, i as isize);
        }
    }
}

pub fn window_closed() {
    MAIN.store(0, Ordering::Release);
}

fn bring_to_front() -> bool {
    let h = MAIN.load(Ordering::Acquire) as HWND;
    if h.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
    true
}

// ---------------------------------------------------------------- arranque automático

const TASK: &str = "Brisa";

fn schtasks(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(crate::hw::system32("schtasks.exe"))
        .args(args)
        .creation_flags(0x0800_0000)
        .status()
        .is_ok_and(|s| s.success())
}

/// %ProgramFiles%\Brisa, preguntado a Windows.
pub fn install_dir() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    unsafe {
        let mut p: *mut u16 = null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, null_mut(), &mut p) == 0 && !p.is_null();
        let dir = ok.then(|| {
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        });
        CoTaskMemFree(p.cast());
        Some(std::path::PathBuf::from(dir?).join("Brisa"))
    }
}

/// Copia el ejecutable a Archivos de programa. La tarea de inicio corre con permisos y sin
/// preguntar, así que no puede apuntar a una carpeta donde cualquier programa pueda reemplazarlo.
fn install_copy() -> Option<std::path::PathBuf> {
    let me = std::env::current_exe().ok()?;
    let dir = install_dir()?;
    let dest = dir.join("Brisa.exe");
    if me != dest {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::copy(&me, &dest).ok()?;
    }
    Some(dest)
}

/// Si esta Brisa es más nueva que la instalada para el inicio automático, la actualiza.
pub fn refresh_installed_copy() {
    let (Ok(me), Some(dir)) = (std::env::current_exe(), install_dir()) else { return };
    let dest = dir.join("Brisa.exe");
    if me != dest && dest.exists() && std::fs::read(&me).ok() != std::fs::read(&dest).ok() {
        let _ = std::fs::copy(me, dest);
    }
}

/// Crea una tarea que abre Brisa en la bandeja al iniciar sesión, ya con permisos y sin aviso.
pub fn enable_autostart() -> Option<String> {
    let path = install_copy()?;
    let exe = path.to_string_lossy().into_owned();
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").ok()?, std::env::var("USERNAME").ok()?);
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{u}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="A"><UserId>{u}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="A"><Exec><Command>{e}</Command><Arguments>--hidden</Arguments></Exec></Actions>
</Task>"#,
        u = esc(&user),
        e = esc(&exe)
    );
    let file = path.with_file_name("tarea.xml");
    let bytes: Vec<u8> = std::iter::once(0xFEFFu16).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    std::fs::write(&file, bytes).ok()?;
    let ok = schtasks(&["/Create", "/TN", TASK, "/XML", &file.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(file);
    ok.then_some(exe)
}

pub fn disable_autostart() -> bool {
    if let Some(d) = install_dir()
        && std::env::current_exe().is_ok_and(|e| !e.starts_with(&d))
    {
        let _ = std::fs::remove_file(d.join("Brisa.exe"));
        let _ = std::fs::remove_dir(d);
    }
    schtasks(&["/Delete", "/TN", TASK, "/F"])
}

// ---------------------------------------------------------------- bandeja

struct Tray {
    sh: Arc<Shared>,
    tx: Sender<UiMsg>,
    taskbar_created: u32,
}
// Solo lo usa el hilo de la bandeja, desde su propio procedimiento de ventana.
unsafe impl Sync for Tray {}
unsafe impl Send for Tray {}
static TRAY: OnceLock<Tray> = OnceLock::new();

pub fn spawn_tray(sh: Arc<Shared>, tx: Sender<UiMsg>) {
    std::thread::Builder::new()
        .name("bandeja".into())
        .stack_size(256 * 1024)
        .spawn(move || unsafe {
            let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            let _ = TRAY.set(Tray { sh, tx, taskbar_created });
            let inst = GetModuleHandleW(null());
            let class = wide(TRAY_CLASS);
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_proc),
                hInstance: inst,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            // Ventana superior oculta (no «message-only»): así recibe avisos de apagado y de explorer.
            let h = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
            if h.is_null() {
                return;
            }
            TRAY_HWND.store(h as isize, Ordering::Release);
            for m in [WM_SHOW, taskbar_created] {
                ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, null_mut());
            }
            icon(h, NIM_ADD);
            SetTimer(h, 1, 2000, None);
            let mut msg = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        })
        .expect("no se pudo crear el hilo de la bandeja");
}

pub fn remove_tray() {
    unsafe {
        let h = TRAY_HWND.load(Ordering::Acquire) as HWND;
        if !h.is_null() {
            SendMessageTimeoutW(h, WM_REMOVE, 0, 0, SMTO_ABORTIFHUNG, 1000, null_mut());
        }
    }
}

unsafe fn icon(h: HWND, action: NOTIFY_ICON_MESSAGE) -> bool {
    unsafe {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = h;
        d.uID = 1;
        if action != NIM_DELETE {
            d.uFlags = NIF_TIP | NIF_SHOWTIP;
            let tip = TRAY.get().map_or("Brisa".into(), tooltip);
            for (o, c) in d.szTip[..127].iter_mut().zip(tip.encode_utf16()) {
                *o = c;
            }
        }
        if action == NIM_ADD {
            d.uFlags |= NIF_ICON | NIF_MESSAGE;
            d.uCallbackMessage = WM_TRAY;
            let s = GetSystemMetrics(SM_CXSMICON);
            d.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, s, s, LR_SHARED) as HICON;
        }
        Shell_NotifyIconW(action, &d) != 0
    }
}

fn tooltip(t: &Tray) -> String {
    let (cpu, gpu) = t.sh.temps();
    let f = |n: &str, v: Option<f32>| v.map(|v| format!("{n} {v:.0} °C")).unwrap_or_default();
    let p = t.sh.config().profile;
    let name = PROFILES.iter().find(|x| x.0 == p).map_or("", |x| x.1);
    format!("Brisa, perfil {name}\n{}  {}", f("CPU", cpu), f("GPU", gpu))
}

fn show(t: &Tray) {
    if !bring_to_front() {
        send(t, UiMsg::Show);
    }
}

fn quit(t: &Tray) {
    QUITTING.store(true, Ordering::Release);
    let w = MAIN.load(Ordering::Acquire) as HWND;
    if !w.is_null() {
        unsafe { PostMessageW(w, WM_CLOSE, 0, 0) };
    }
    send(t, UiMsg::Quit);
}

unsafe fn menu(h: HWND, t: &Tray) {
    unsafe {
        let m = CreatePopupMenu();
        let add = |id: usize, flags: u32, s: &str| AppendMenuW(m, MF_STRING | flags, id, wide(s).as_ptr());
        add(ID_OPEN, 0, "Abrir Brisa");
        SetMenuDefaultItem(m, ID_OPEN as u32, 0);
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        let cur = t.sh.config().profile;
        for (i, (p, name)) in PROFILES.iter().enumerate() {
            add(ID_PROFILE + i, if *p == cur { MF_CHECKED } else { 0 }, name);
        }
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        add(ID_QUIT, 0, "Salir");
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(h); // necesario para que el menú se cierre al pulsar fuera
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, 0, h, null()) as usize;
        DestroyMenu(m);
        match id {
            ID_OPEN => show(t),
            ID_QUIT => quit(t),
            i if i >= ID_PROFILE => {
                if let Some((p, _)) = PROFILES.get(i - ID_PROFILE) {
                    let mut c = t.sh.config();
                    c.profile = *p;
                    t.sh.set_config(&c);
                    icon(h, NIM_MODIFY);
                }
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn tray_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let Some(t) = TRAY.get() else { return DefWindowProcW(h, msg, w, l) };
        match msg {
            WM_TRAY => match l as u32 {
                WM_LBUTTONUP => show(t),
                WM_RBUTTONUP => menu(h, t),
                _ => {}
            },
            WM_SHOW => show(t),
            // Si el explorador estaba ocupado al iniciar sesión, el icono se añade en cuanto se pueda.
            WM_TIMER => {
                if !icon(h, NIM_MODIFY) {
                    icon(h, NIM_ADD);
                }
            }
            // Windows se apaga o cierra sesión: los ventiladores vuelven a la BIOS antes de salir.
            WM_ENDSESSION if w != 0 => t.sh.quit(),
            // Petición externa de cierre (instaladores, taskkill): salida normal, restaurando la BIOS.
            WM_CLOSE => quit(t),
            WM_REMOVE => {
                DestroyWindow(h);
            }
            WM_DESTROY => {
                icon(h, NIM_DELETE);
                PostQuitMessage(0);
            }
            m if m == t.taskbar_created => {
                icon(h, NIM_ADD);
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    /// Crea y borra la tarea de verdad: `cargo test -- --ignored` desde una consola de administrador.
    #[test]
    #[ignore = "necesita administrador"]
    fn autostart_task_is_created_and_removed() {
        let exe = super::enable_autostart().expect("no se creó la tarea");
        assert!(std::path::Path::new(&exe).exists());
        assert!(super::schtasks(&["/Query", "/TN", super::TASK]));
        assert!(super::disable_autostart());
        assert!(!super::schtasks(&["/Query", "/TN", super::TASK]));
        assert!(!std::path::Path::new(&exe).exists());
    }
}
