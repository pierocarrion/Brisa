//! La ventana: une winit, egui y el pintor propio (`raster`), y lleva el resultado a la pantalla
//! con GDI. No hay ningún contexto gráfico.

use super::raster::Raster;
use super::{App, theme};
use crate::engine::{Cmd, Shared};
use crate::win;
use egui::ViewportId;
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, ReleaseDC, SRCCOPY, SelectObject,
};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

/// Ni el ratón más rápido justifica más de 60 fotogramas por segundo.
const MIN_FRAME: Duration = Duration::from_millis(16);

struct Wake(Instant);

thread_local! {
    /// winit solo deja crear un bucle de eventos por proceso: se conserva entre aperturas.
    static LOOP: RefCell<Option<EventLoop<Wake>>> = const { RefCell::new(None) };
}

/// Imagen en memoria de la ventana, compartida con GDI.
struct Canvas {
    dc: HDC,
    bmp: HBITMAP,
    old: *mut core::ffi::c_void,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // de arriba abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Self { dc, bmp, old, bits: bits.cast(), w, h })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            GdiFlush(); // que GDI termine de copiar antes de volver a escribir
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }

    fn present(&self, h: HWND, areas: &[super::raster::Area]) {
        unsafe {
            let dc = GetDC(h);
            for a in areas {
                BitBlt(dc, a.x0, a.y0, a.x1 - a.x0, a.y1 - a.y0, self.dc, a.x0, a.y0, SRCCOPY);
            }
            ReleaseDC(h, dc);
        }
    }

    fn present_all(&self, h: HWND) {
        self.present(h, &[super::raster::Area { x0: 0, y0: 0, x1: self.w, y1: self.h }]);
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

struct Win {
    state: egui_winit::State,
    canvas: Option<Canvas>,
    raster: Raster,
    hwnd: HWND,
    window: Window,
}

struct Host {
    ctx: egui::Context,
    app: App,
    sh: Arc<Shared>,
    win: Option<Win>,
    next: Option<Instant>,
    last: Instant,
    minimized: bool,
    failed: bool,
    /// Momento de devolver la memoria que solo hizo falta para arrancar.
    settle: Option<Instant>,
}

/// Abre la ventana y espera a que se cierre. `false` si no se pudo crear.
pub fn run(app: App, sh: Arc<Shared>, ctx: egui::Context) -> bool {
    LOOP.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = EventLoop::with_user_event().build().ok();
        }
        let Some(el) = slot.as_mut() else { return false };
        let proxy = Mutex::new(el.create_proxy());
        let here = std::thread::current().id();
        ctx.set_request_repaint_callback(move |r| {
            // Lo que pide la propia interfaz llega por `repaint_delay`; esto es para el motor.
            if std::thread::current().id() != here
                && let Ok(p) = proxy.lock()
            {
                let _ = p.send_event(Wake(Instant::now() + r.delay));
            }
        });
        let mut host = Host { ctx, app, sh, win: None, next: None, last: Instant::now(), minimized: false, failed: false, settle: None };
        let ok = el.run_app_on_demand(&mut host).is_ok();
        ok && !host.failed
    })
}

impl Host {
    fn open(&mut self, el: &ActiveEventLoop) -> Option<Win> {
        let size = LogicalSize::new(1200.0, 780.0);
        let mut attrs = Window::default_attributes()
            .with_title(super::TITLE)
            .with_inner_size(size)
            .with_min_inner_size(LogicalSize::new(1000.0, 660.0))
            .with_visible(false); // aparece ya pintada, sin destello blanco
        if let Some(m) = el.primary_monitor() {
            let s = size.to_physical::<i32>(m.scale_factor());
            let (p, a) = (m.position(), m.size());
            let at = |o: i32, total: u32, used: i32| o + (total as i32 - used).max(0) / 2;
            attrs = attrs.with_position(PhysicalPosition::new(at(p.x, a.width, s.width), at(p.y, a.height, s.height)));
        }
        let window = el.create_window(attrs).ok()?;
        let RawWindowHandle::Win32(h) = window.window_handle().ok()?.as_raw() else { return None };
        let hwnd = h.hwnd.get() as HWND;
        let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
        win::adopt_window(hwnd, rgb(theme::SIDE), rgb(theme::INK2));
        let state = egui_winit::State::new(
            self.ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(2048),
        );
        Some(Win { state, canvas: None, raster: Raster::default(), hwnd, window })
    }

    fn paint(&mut self, el: &ActiveEventLoop) {
        self.next = None;
        self.last = Instant::now();
        let Some(w) = &mut self.win else { return };
        let size = w.window.inner_size();
        let (cw, ch) = (size.width as i32, size.height as i32);
        if cw == 0 || ch == 0 || self.minimized {
            return;
        }
        if w.canvas.as_ref().is_none_or(|c| (c.w, c.h) != (cw, ch)) {
            w.canvas = None;
            w.canvas = Canvas::new(cw, ch);
            w.raster.invalidate();
        }
        let Some(canvas) = &mut w.canvas else { return };
        let input = w.state.take_egui_input(&w.window);
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.ui(ui));
        w.state.handle_platform_output(&w.window, out.platform_output);
        w.raster.textures(&out.textures_delta);
        out.textures_delta.clear();
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let bg = theme::BG;
        let bg = (bg.r() as u32) << 16 | (bg.g() as u32) << 8 | bg.b() as u32;
        let dirty = w.raster.paint(&prims, out.pixels_per_point, canvas.pixels(), cw, ch, bg);
        canvas.present(w.hwnd, &dirty);
        if let Some(v) = out.viewport_output.get(&ViewportId::ROOT)
            && v.repaint_delay < Duration::from_secs(3600)
        {
            self.wake(Instant::now() + v.repaint_delay);
        }
        if win::QUITTING.load(Ordering::Acquire) {
            el.exit();
        }
    }

    fn wake(&mut self, at: Instant) {
        let at = at.max(self.last + MIN_FRAME);
        self.next = Some(self.next.map_or(at, |n| n.min(at)));
    }

    /// Minimizada se comporta como en la bandeja: nadie la ve, así que no se mide de más.
    fn set_minimized(&mut self, m: bool) {
        if m != self.minimized {
            self.minimized = m;
            self.sh.visible.store(!m, Ordering::Relaxed);
            self.sh.send(Cmd::Wake);
            self.wake(Instant::now());
            if m {
                win::trim_memory();
            }
        }
    }
}

impl ApplicationHandler<Wake> for Host {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        self.win = self.open(el);
        self.failed = self.win.is_none();
        if self.failed {
            return el.exit();
        }
        self.settle = Some(Instant::now() + Duration::from_secs(6));
        self.paint(el);
        if let Some(w) = &self.win {
            w.window.set_visible(true);
            w.window.focus_window();
            if let Some(c) = &w.canvas {
                c.present_all(w.hwnd);
            }
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, _: StartCause) {}

    fn user_event(&mut self, _: &ActiveEventLoop, e: Wake) {
        if !self.minimized {
            self.wake(e.0);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(w) = &mut self.win else { return };
        match e {
            WindowEvent::CloseRequested => return el.exit(),
            // Windows pide rehacer la imagen (otra ventana la tapaba): basta con volver a copiarla.
            WindowEvent::RedrawRequested => {
                if let Some(c) = &w.canvas {
                    c.present_all(w.hwnd);
                }
                return;
            }
            _ => {}
        }
        let r = w.state.on_window_event(&w.window, &e);
        match e {
            WindowEvent::Resized(s) => {
                self.set_minimized(s.width == 0 || s.height == 0);
                // Al arrastrar el borde, Windows no devuelve el control hasta soltar: se pinta aquí.
                self.paint(el);
            }
            WindowEvent::ScaleFactorChanged { .. } => w.raster.invalidate(),
            _ if r.repaint => self.wake(Instant::now()),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.next.is_some_and(|n| n <= Instant::now()) {
            self.paint(el);
        }
        if self.settle.is_some_and(|t| t <= Instant::now()) {
            self.settle = None;
            win::trim_memory();
        }
        el.set_control_flow(match self.next {
            Some(n) => ControlFlow::WaitUntil(n),
            None => ControlFlow::Wait,
        });
    }
}
