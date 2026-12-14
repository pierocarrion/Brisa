//! Temperatura de los módulos DDR5: cada uno lleva un sensor en su concentrador SPD5118.
//!
//! Solo lecturas, sobre registros de estado, y con el mutex del bus SMBus que comparten las
//! demás herramientas. Nunca se escribe en el SPD.

use super::pawnio::Module;
use super::sync::NamedMutex;

static PIIX4: &[u8] = include_bytes!("../../vendor/pawnio/SmbusPIIX4.bin");

const READ: u64 = 1;
const BYTE_DATA: u64 = 2;
const WORD_DATA: u64 = 3;

pub struct Dimms {
    m: Module,
    bus: NamedMutex,
    slots: Vec<u64>,
}

impl Dimms {
    pub fn new() -> Option<Self> {
        let m = Module::load(PIIX4).ok()?;
        let mut s = Self { m, bus: NamedMutex::open("Global\\Access_SMBUS.HTP.Method"), slots: vec![] };
        let slots = {
            let _g = s.bus.lock(500)?;
            // MR0 y MR1 identifican al SPD5118; a lo que no responda así no se le pregunta nada más.
            (0x50..0x58u64)
                .filter(|a| s.xfer(*a, 0, BYTE_DATA) == Some(0x51) && s.xfer(*a, 1, BYTE_DATA) == Some(0x18))
                .collect::<Vec<_>>()
        };
        s.slots = slots;
        (!s.slots.is_empty()).then_some(s)
    }

    fn xfer(&self, addr: u64, reg: u64, protocol: u64) -> Option<u16> {
        let mut out = [0u64; 5];
        let mask = if protocol == BYTE_DATA { 0xFF } else { 0xFFFF };
        self.m.exec("ioctl_smbus_xfer", &[addr, READ, reg, protocol, 0, 0, 0, 0, 0], &mut out).ok()?;
        Some((out[0] & mask) as u16)
    }

    pub fn read(&self) -> Vec<f32> {
        let Some(_g) = self.bus.lock(200) else { return vec![] };
        self.slots.iter().filter_map(|a| self.xfer(*a, 0x31, WORD_DATA).and_then(decode)).collect()
    }
}

/// MR49/MR50: complemento a dos de 11 bits, en pasos de 0,25 °C, desplazado 2 bits.
fn decode(raw: u16) -> Option<f32> {
    let v = ((raw >> 2) & 0x7FF) as i16;
    let v = if v & 0x400 != 0 { v - 0x800 } else { v };
    let t = v as f32 * 0.25;
    (t > 0.0 && t < 120.0).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decodes_spd5118_temperature() {
        assert_eq!(decode((45 * 4) << 2), Some(45.0));
        assert_eq!(decode((45 * 4 + 1) << 2), Some(45.25));
        assert_eq!(decode(0), None);
        assert_eq!(decode(0x1FFC), None); // −0,25 °C
    }
}
