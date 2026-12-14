//! Preferencias y perfiles de ventilador. Se guardan en %APPDATA%\Brisa\config.json.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Source {
    Cpu,
    Gpu,
    Board,
    Hottest,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    Bios,
    Fixed,
    Curve,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Profile {
    Bios,
    Quiet,
    Balanced,
    Turbo,
    Max,
    Custom,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Cpu,
    Pump,
    Chassis,
    Gpu,
}

impl Role {
    /// Porcentaje mínimo permitido. Una bomba lenta o un CPU sin aire dañan el equipo.
    pub fn floor(self) -> f32 {
        match self {
            Role::Cpu => 20.0,
            Role::Pump => 60.0,
            Role::Chassis | Role::Gpu => 0.0,
        }
    }
}

/// Tope del ajuste de protección. Un 7800X3D se frena solo a 89 °C: más arriba nunca saltaría.
pub const GUARD_MAX: f32 = 88.0;

/// Puntos (temperatura °C, velocidad %), ordenados por temperatura.
pub type Curve = Vec<[f32; 2]>;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct FanCfg {
    pub mode: Mode,
    pub fixed: f32,
    pub source: Source,
    pub curve: Curve,
}

impl FanCfg {
    pub fn preset(profile: Profile, role: Role) -> Self {
        let source = match role {
            Role::Cpu | Role::Pump => Source::Cpu,
            Role::Gpu => Source::Gpu,
            Role::Chassis => Source::Hottest,
        };
        let curve: &[[f32; 2]] = match (profile, role) {
            (Profile::Quiet, Role::Gpu) => &[[40.0, 0.0], [55.0, 30.0], [68.0, 42.0], [78.0, 62.0], [85.0, 100.0]],
            (Profile::Turbo, Role::Gpu) => &[[30.0, 40.0], [50.0, 58.0], [62.0, 78.0], [72.0, 100.0]],
            (_, Role::Gpu) => &[[40.0, 0.0], [50.0, 34.0], [64.0, 54.0], [74.0, 78.0], [82.0, 100.0]],
            (Profile::Quiet, _) => &[[35.0, 24.0], [55.0, 32.0], [68.0, 48.0], [78.0, 72.0], [86.0, 100.0]],
            (Profile::Turbo, _) => &[[30.0, 48.0], [50.0, 64.0], [62.0, 84.0], [72.0, 100.0]],
            _ => &[[32.0, 30.0], [50.0, 42.0], [64.0, 62.0], [76.0, 84.0], [84.0, 100.0]],
        };
        let mode = match (profile, role) {
            (Profile::Bios, _) => Mode::Bios,
            (Profile::Max, _) => Mode::Fixed,
            // Los perfiles no tocan la bomba: la BIOS ya la lleva a su régimen correcto.
            (_, Role::Pump) => Mode::Bios,
            _ => Mode::Curve,
        };
        Self { mode, fixed: if profile == Profile::Max { 100.0 } else { 70.0 }, source, curve: curve.to_vec() }
    }
}

pub fn eval(curve: &[[f32; 2]], t: f32) -> f32 {
    let (Some(first), Some(last)) = (curve.first(), curve.last()) else { return 100.0 };
    if t <= first[0] {
        return first[1];
    }
    for w in curve.windows(2) {
        if t <= w[1][0] {
            let k = (t - w[0][0]) / (w[1][0] - w[0][0]).max(0.01);
            return w[0][1] + (w[1][1] - w[0][1]) * k;
        }
    }
    last[1]
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub profile: Profile,
    pub custom: BTreeMap<String, FanCfg>,
    pub names: BTreeMap<String, String>,
    pub interval_ms: u64,
    pub animations: bool,
    pub close_to_tray: bool,
    pub show_empty: bool,
    pub guard_temp: f32,
    pub gpu_power: Option<u32>,
    pub autostart: Option<String>,
    pub lights: crate::lights::LightsCfg,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            // Brisa controla desde el primer momento, con una curva prudente y la bomba en la BIOS.
            profile: Profile::Balanced,
            custom: BTreeMap::new(),
            names: BTreeMap::new(),
            interval_ms: 1000,
            animations: true,
            close_to_tray: true,
            show_empty: false,
            guard_temp: 87.0,
            gpu_power: None,
            autostart: None,
            lights: Default::default(),
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Brisa")
}

/// Escribe en un temporal y renombra, para no dejar nunca un archivo a medias.
pub fn write_atomic(name: &str, data: &[u8]) -> std::io::Result<()> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    let tmp = d.join(format!("{name}.tmp"));
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, d.join(name))
}

impl Config {
    pub fn load() -> Self {
        let mut c: Self = std::fs::read(dir().join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        c.sanitize();
        c
    }

    /// El archivo es editable a mano: aquí se descarta cualquier valor fuera de rango.
    fn sanitize(&mut self) {
        self.interval_ms = self.interval_ms.clamp(500, 5000);
        self.guard_temp = if self.guard_temp.is_finite() { self.guard_temp.clamp(70.0, GUARD_MAX) } else { 87.0 };
        self.lights.sanitize();
        for f in self.custom.values_mut() {
            f.fixed = if f.fixed.is_finite() { f.fixed.clamp(0.0, 100.0) } else { 100.0 };
            f.curve.retain(|p| p[0].is_finite() && p[1].is_finite());
            for p in &mut f.curve {
                *p = [p[0].clamp(20.0, 100.0), p[1].clamp(0.0, 100.0)];
            }
            f.curve.sort_by(|a, b| a[0].total_cmp(&b[0]));
            if f.curve.len() < 2 {
                f.curve = FanCfg::preset(Profile::Balanced, Role::Cpu).curve;
            }
        }
    }

    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = write_atomic("config.json", &b);
        }
    }

    /// Ajuste que aplica ahora mismo a un ventilador, según el perfil activo.
    pub fn effective(&self, id: &str, role: Role) -> FanCfg {
        match self.profile {
            Profile::Custom => self.custom.get(id).cloned().unwrap_or_else(|| FanCfg::preset(Profile::Bios, role)),
            p => FanCfg::preset(p, role),
        }
    }

    /// Edita un ventilador. Si había un perfil predefinido, parte de él y pasa a «Mío».
    pub fn edit(&mut self, fans: &[(String, Role)], id: &str, f: impl FnOnce(&mut FanCfg)) {
        if self.profile != Profile::Custom {
            let now: Vec<_> = fans.iter().map(|(i, r)| (i.clone(), self.effective(i, *r))).collect();
            self.custom.extend(now);
            self.profile = Profile::Custom;
        }
        let role = fans.iter().find(|x| x.0 == id).map_or(Role::Chassis, |x| x.1);
        f(self.custom.entry(id.to_owned()).or_insert_with(|| FanCfg::preset(Profile::Bios, role)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_never_take_the_pump_from_the_bios() {
        for p in [Profile::Quiet, Profile::Balanced, Profile::Turbo, Profile::Bios] {
            assert_eq!(FanCfg::preset(p, Role::Pump).mode, Mode::Bios);
        }
        assert_eq!(FanCfg::preset(Profile::Max, Role::Pump).fixed, 100.0);
    }

    #[test]
    fn editing_a_preset_becomes_custom_and_keeps_the_rest() {
        let fans = vec![("mb1".to_string(), Role::Cpu), ("gpu".to_string(), Role::Gpu)];
        let mut c = Config { profile: Profile::Turbo, ..Default::default() };
        c.edit(&fans, "mb1", |f| f.fixed = 33.0);
        assert_eq!(c.profile, Profile::Custom);
        assert_eq!(c.effective("gpu", Role::Gpu), FanCfg::preset(Profile::Turbo, Role::Gpu));
        assert_eq!(c.effective("mb1", Role::Cpu).fixed, 33.0);
    }

    #[test]
    fn hostile_config_is_sanitized() {
        let mut c: Config = serde_json::from_str(
            r#"{"interval_ms":0,"guard_temp":500,"custom":{"mb1":{"mode":"Curve","fixed":-9,"source":"Cpu","curve":[[999,-5]]}}}"#,
        )
        .unwrap();
        c.sanitize();
        assert_eq!(c.interval_ms, 500);
        assert_eq!(c.guard_temp, GUARD_MAX);
        assert!(c.custom["mb1"].curve.len() >= 2 && c.custom["mb1"].fixed == 0.0);
    }

    #[test]
    fn all_presets_are_monotonic_and_reach_full_speed() {
        for p in [Profile::Quiet, Profile::Balanced, Profile::Turbo] {
            for r in [Role::Cpu, Role::Chassis, Role::Gpu] {
                let c = FanCfg::preset(p, r).curve;
                assert!(c.windows(2).all(|w| w[0][0] < w[1][0] && w[0][1] <= w[1][1]));
                assert_eq!(eval(&c, 88.0), 100.0);
            }
        }
    }
}
