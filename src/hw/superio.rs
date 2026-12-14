//! Chip Super I/O Nuvoton NCT67xx: RPM, temperaturas y PWM de los ventiladores de la placa.
//!
//! Mapa de registros contrastado con el driver `nct6775` de Linux y LibreHardwareMonitor.
//! Todo acceso se hace con el mutex global del bus ISA tomado, igual que las demás
//! herramientas de monitoreo, para no pisarse con ellas.

use super::pawnio::{Module, OpenError};
use super::sync::NamedMutex;
use std::cell::Cell;

static LPC_IO: &[u8] = include_bytes!("../../vendor/pawnio/LpcIO.bin");

pub const CHANNELS: usize = 7;
const FAN_COUNT: [u16; CHANNELS] = [0x4B0, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC];
const PWM_OUT_6701: [u16; CHANNELS] = [0x001, 0x003, 0x011, 0x013, 0x015, 0x017, 0x029];
const PWM_OUT_6799: [u16; CHANNELS] = [0x001, 0x003, 0x011, 0x013, 0x015, 0xA09, 0xB09];
const PWM_CMD: [u16; CHANNELS] = [0x109, 0x209, 0x309, 0x809, 0x909, 0xA09, 0xB09];
const FAN_MODE: [u16; CHANNELS] = [0x102, 0x202, 0x302, 0x802, 0x902, 0xA02, 0xB02];

const REG_TEMP_BOARD: u16 = 0x490; // SYSTIN
const REG_TEMP_CPU: u16 = 0x4F4; // PECI 0 calibrado: el chip recibe aquí la temperatura del CPU

pub struct SuperIo {
    io: Module,
    isa: NamedMutex,
    base: u16,
    pub chip: &'static str,
    pub chip_id: u16,
    pwm_out: &'static [u16; CHANNELS],
    bank: Cell<Option<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelRegs {
    pub mode: u8,
    pub pwm: u8,
}

impl ChannelRegs {
    pub fn manual(self) -> bool {
        self.mode & 0xF0 == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetectError {
    Driver(OpenError),
    Unsupported(Vec<u16>),
    Busy,
}

fn chip_name(id: u16) -> Option<&'static str> {
    Some(match id {
        0xD806 => "NCT6701D",
        _ => match id & 0xFFF8 {
            0xC560 => "NCT6779D",
            0xC800 => "NCT6791D",
            0xC910 => "NCT6792D",
            0xD120 => "NCT6793D",
            0xD350 => "NCT6795D",
            0xD420 => "NCT6796D",
            0xD450 => "NCT6797D",
            0xD428 => "NCT6798D",
            0xD800 => "NCT6799D",
            _ => return None,
        },
    })
}

impl SuperIo {
    /// Localiza el chip. Los servicios de ASUS lo usan sin respetar el mutex del bus: si coinciden
    /// con la búsqueda, esta copia del módulo se queda sin acceso y todo se lee 0xFF. Por eso cada
    /// intento se comprueba leyendo de verdad, y se repite.
    pub fn detect() -> Result<Self, DetectError> {
        let mut last = Err(DetectError::Busy);
        for i in 0..6 {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(30 * i));
            }
            last = Self::detect_once();
            match &last {
                Ok(s) if s.responds() => return last,
                Err(DetectError::Driver(_)) => return last, // sin driver o sin permiso, insistir no sirve
                _ => {}
            }
        }
        last.and(Err(DetectError::Busy))
    }

    fn responds(&self) -> bool {
        let port = (self.base + 6) as u64;
        self.with(|s| {
            let mut v = [0u64; 1];
            s.io.exec("ioctl_pio_inb", &[port], &mut v).is_ok() && FAN_MODE.iter().any(|r| s.read(*r) != 0xFF)
        })
        .unwrap_or(false)
    }

    fn detect_once() -> Result<Self, DetectError> {
        let io = Module::load(LPC_IO).map_err(DetectError::Driver)?;
        let isa = NamedMutex::open("Global\\Access_ISABUS.HTP.Method");
        let mut seen = Vec::new();
        let mut found = None;
        {
            let _g = isa.lock(500).ok_or(DetectError::Busy)?;
            for slot in 0..2u64 {
                if io.exec("ioctl_select_slot", &[slot], &mut []).is_err() {
                    continue;
                }
                let port: u64 = if slot == 0 { 0x2E } else { 0x4E };
                let cfg_in = |r: u64| io.call1("ioctl_superio_inb", r).unwrap_or(0xFF) as u8;
                let cfg_inw = |r: u64| io.call1("ioctl_superio_inw", r).unwrap_or(0xFFFF) as u16;
                let cfg_out = |r: u64, v: u64| io.exec("ioctl_superio_outb", &[r, v], &mut []);
                let _ = io.exec("ioctl_pio_outb", &[port, 0x87], &mut []);
                let _ = io.exec("ioctl_pio_outb", &[port, 0x87], &mut []);
                let id = cfg_inw(0x20);
                if let Some(chip) = chip_name(id) {
                    let _ = io.exec("ioctl_find_bars", &[], &mut []);
                    let _ = cfg_out(0x07, 0x0B); // dispositivo lógico: monitor de hardware
                    // Otro programa pudo cambiar la selección: no se escribe nada sin confirmarla.
                    let mine = || cfg_in(0x07) == 0x0B && cfg_inw(0x20) == id;
                    if cfg_in(0x30) & 1 == 0 && mine() {
                        let _ = cfg_out(0x30, 1);
                    }
                    let valid = |a: u16| a >= 0x100 && a & 0xF000 == 0;
                    let mut base = cfg_inw(0x60);
                    if !valid(base) {
                        base = cfg_inw(0x64);
                    }
                    // Algunas BIOS bloquean la ventana de E/S del monitor (bit 4 de CR28).
                    let opt = cfg_in(0x28);
                    if opt != 0xFF && opt & 0x10 != 0 && mine() {
                        let _ = cfg_out(0x28, (opt & !0x10) as u64);
                    }
                    if valid(base) && mine() {
                        found = Some((base & 0xFFF8, chip, id));
                    }
                } else if id != 0xFFFF && id != 0 {
                    seen.push(id);
                }
                let _ = io.exec("ioctl_pio_outb", &[port, 0xAA], &mut []);
                if found.is_some() {
                    break;
                }
            }
        }
        let Some((base, chip, chip_id)) = found else {
            return Err(DetectError::Unsupported(seen));
        };
        let pwm_out = if chip == "NCT6799D" || chip == "NCT6798D" || chip == "NCT6797D" {
            &PWM_OUT_6799
        } else {
            &PWM_OUT_6701
        };
        let s = Self { io, isa, base, chip, chip_id, pwm_out, bank: Cell::new(None) };
        // Comprobación de identidad: el fabricante Nuvoton/Winbond es 0x5CA3.
        // El NCT6701D no siempre lo expone, así que ahí basta con el ID de configuración.
        let vendor = s.with(|s| (s.read(0x804F) as u16) << 8 | s.read(0x004F) as u16);
        match vendor {
            None => Err(DetectError::Busy),
            Some(v) if v != 0x5CA3 && chip != "NCT6701D" => Err(DetectError::Unsupported(vec![chip_id])),
            _ => Ok(s),
        }
    }

    /// Ejecuta `f` con el bus reservado. `None` si otro programa lo tiene ocupado.
    fn with<R>(&self, f: impl FnOnce(&Self) -> R) -> Option<R> {
        self.with_wait(200, f)
    }

    fn with_wait<R>(&self, ms: u32, f: impl FnOnce(&Self) -> R) -> Option<R> {
        let _g = self.isa.lock(ms)?;
        self.bank.set(None); // otro programa pudo cambiar el banco desde la última vez
        Some(f(self))
    }

    fn outb(&self, port: u16, v: u8) {
        let _ = self.io.exec("ioctl_pio_outb", &[port as u64, v as u64], &mut []);
    }
    fn select(&self, reg: u16) {
        let bank = (reg >> 8) as u8;
        if self.bank.get() != Some(bank) {
            self.outb(self.base + 5, 0x4E);
            self.outb(self.base + 6, bank);
            self.bank.set(Some(bank));
        }
        self.outb(self.base + 5, reg as u8);
    }
    fn read(&self, reg: u16) -> u8 {
        self.select(reg);
        self.io.call1("ioctl_pio_inb", (self.base + 6) as u64).unwrap_or(0xFF) as u8
    }
    fn write(&self, reg: u16, v: u8) {
        self.select(reg);
        self.outb(self.base + 6, v);
    }

    /// Lee RPM, salida PWM real (0-255) y temperatura de la placa en una sola toma del bus.
    pub fn sample(&self) -> Option<BoardSample> {
        self.with(|s| {
            let mut b = BoardSample::default();
            for i in 0..CHANNELS {
                let hi = s.read(FAN_COUNT[i]) as u32;
                let lo = s.read(FAN_COUNT[i] + 1) as u32;
                let count = hi << 5 | (lo & 0x1F);
                b.rpm[i] = if (0x15..0x1FFF).contains(&count) { 1_350_000 / count } else { 0 };
            }
            for i in 0..CHANNELS {
                b.pwm[i] = s.read(s.pwm_out[i]);
            }
            for i in 0..CHANNELS {
                b.mode[i] = s.read(FAN_MODE[i]);
                b.cmd[i] = s.read(PWM_CMD[i]);
            }
            b.board_temp = decode_temp(s.read(REG_TEMP_BOARD));
            b.cpu_temp = decode_temp(s.read(REG_TEMP_CPU)).filter(|t| *t > 0.0);
            b
        })
    }

    /// `None` si el bus está ocupado o el chip no responde (lee todo 0xFF).
    pub fn read_channels(&self) -> Option<[ChannelRegs; CHANNELS]> {
        self.with_wait(1000, |s| {
            std::array::from_fn(|i| ChannelRegs { mode: s.read(FAN_MODE[i]), pwm: s.read(PWM_CMD[i]) })
        })
        .filter(|r: &[ChannelRegs; CHANNELS]| r.iter().all(|c| c.mode != 0xFF))
    }

    /// Modo manual con el ciclo indicado. Conserva los bits bajos del registro de modo.
    pub fn set_pwm(&self, ch: usize, pwm: u8) -> bool {
        self.set_pwm_wait(ch, pwm, 200)
    }

    /// Igual, pero esperando más al bus: para la protección térmica.
    pub fn set_pwm_wait(&self, ch: usize, pwm: u8, ms: u32) -> bool {
        self.with_wait(ms, |s| {
            let mode = s.read(FAN_MODE[ch]);
            if mode & 0xF0 != 0 {
                s.write(FAN_MODE[ch], mode & 0x0F);
            }
            s.write(PWM_CMD[ch], pwm);
            // El modo también se comprueba: un chip que no responde devuelve 0xFF a todo.
            s.read(FAN_MODE[ch]) & 0xF0 == 0 && s.read(PWM_CMD[ch]) == pwm
        })
        .unwrap_or(false)
    }

    /// Devuelve el canal a como lo dejó la BIOS.
    pub fn restore(&self, ch: usize, regs: ChannelRegs) -> bool {
        self.with(|s| {
            s.write(PWM_CMD[ch], regs.pwm);
            s.write(FAN_MODE[ch], regs.mode);
            s.read(FAN_MODE[ch]) == regs.mode
        })
        .unwrap_or(false)
    }

    /// Volcado de solo lectura para diagnóstico.
    pub fn dump(&self) -> String {
        use std::fmt::Write;
        let mut o = String::new();
        let _ = writeln!(o, "chip {} id {:04X} base {:03X}", self.chip, self.chip_id, self.base);
        let ranges: &[(u16, u16)] = &[
            (0x000, 0x07F), (0x100, 0x13F), (0x200, 0x23F), (0x300, 0x33F), (0x400, 0x41F), (0x480, 0x4FF),
            (0x150, 0x15F), (0x620, 0x62F), (0x670, 0x67F), (0x800, 0x83F), (0x900, 0x93F), (0xA00, 0xA3F),
            (0xB00, 0xB3F), (0xC00, 0xC2F),
        ];
        for &(a, b) in ranges {
            let mut r = a;
            while r <= b {
                let row = self.with(|s| (0..16).map(|k| s.read(r + k)).collect::<Vec<_>>());
                let _ = writeln!(o, "{r:03X}: {}", row.map_or("ocupado".into(), |v| {
                    v.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
                }));
                r += 16;
            }
        }
        o
    }
}

fn decode_temp(raw: u8) -> Option<f32> {
    match raw {
        0x00 | 0xA0 | 0x7E..=0x80 | 0xFF => None,
        v => Some(v as i8 as f32),
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct BoardSample {
    pub rpm: [u32; CHANNELS],
    pub pwm: [u8; CHANNELS],
    pub mode: [u8; CHANNELS],
    pub cmd: [u8; CHANNELS],
    pub board_temp: Option<f32>,
    pub cpu_temp: Option<f32>,
}

impl BoardSample {
    /// Tras suspender, algunas BIOS vuelven a cerrar el acceso al monitor: todo se lee 0xFF.
    pub fn dead(&self) -> bool {
        self.mode.iter().all(|m| *m == 0xFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Busca el chip muchas veces con los servicios de ASUS activos. Necesita administrador.
    #[test]
    #[ignore = "necesita administrador y PawnIO"]
    fn detection_survives_other_programs() {
        let (mut once, mut full) = (0, 0);
        const N: usize = 60;
        for _ in 0..N {
            once += SuperIo::detect_once().is_ok_and(|s| s.responds()) as usize;
            full += SuperIo::detect().is_ok_and(|s| s.sample().is_some_and(|b| !b.dead())) as usize;
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
        println!("un intento: {once}/{N}   con reintentos: {full}/{N}");
        assert_eq!(full, N);
    }
}
