//! Эквалайзер на 10 полос, громкость и измерение уровня для анимации.

pub const BANDS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];
pub const LIMIT: i8 = 12;

pub const PRESETS: [(&str, [i8; 10]); 8] = [
    ("РОВНЫЙ", [0; 10]),
    ("БАС", [8, 7, 5, 3, 0, 0, 0, 0, 0, 0]),
    ("ВОКАЛ", [-3, -2, -1, 1, 4, 5, 4, 2, 0, -1]),
    ("РОК", [5, 4, 2, 0, -2, -1, 1, 3, 4, 4]),
    ("ПОП", [-1, 0, 2, 4, 4, 2, 0, -1, 1, 2]),
    ("ЭЛЕКТРО", [6, 5, 2, 0, -2, 1, 0, 2, 5, 6]),
    ("КЛАССИКА", [3, 2, 1, 0, 0, 0, -1, 1, 3, 4]),
    ("НОЧЬ", [-5, -3, -1, 1, 2, 2, 1, -1, -3, -5]),
];

#[derive(Clone, Copy, Default)]
struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32 }

impl Biquad {
    fn peak(freq: f32, db: f32, rate: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w = std::f32::consts::TAU * freq / rate;
        let alpha = w.sin() / (2.0 * 1.2);
        let a0 = 1.0 + alpha / a;
        Biquad { b0: (1.0 + alpha * a) / a0, b1: -2.0 * w.cos() / a0, b2: (1.0 - alpha * a) / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - alpha / a) / a0 }
    }
}

pub struct Equalizer {
    rate: f32,
    channels: usize,
    filters: Vec<Biquad>,
    state: Vec<[f32; 2]>,
    preamp: f32,
}

impl Equalizer {
    pub fn new(rate: u32, channels: usize) -> Self {
        Equalizer { rate: rate as f32, channels: channels.max(1), filters: Vec::new(), state: Vec::new(), preamp: 1.0 }
    }

    pub fn set(&mut self, gains: &[i8; 10]) {
        self.filters = BANDS.iter().zip(gains).filter(|(f, g)| **g != 0 && **f < self.rate * 0.45)
            .map(|(f, g)| Biquad::peak(*f, *g as f32, self.rate)).collect();
        self.state = vec![[0.0; 2]; self.filters.len() * self.channels];
        // запас по громкости, чтобы усиление не давало хрип
        let top = gains.iter().copied().max().unwrap_or(0).max(0) as f32;
        self.preamp = 10f32.powf(-top * 0.6 / 20.0);
    }

    /// Обрабатывает чередующиеся отсчёты и возвращает уровень 0..1.
    pub fn process(&mut self, data: &mut [i16], volume: u32) -> f32 {
        let vol = (volume.min(100) as f32 / 100.0).powi(2);
        let mut energy = 0.0f64;
        for (i, s) in data.iter_mut().enumerate() {
            let ch = i % self.channels;
            let mut x = *s as f32 / 32768.0;
            energy += (x * x) as f64;
            x *= self.preamp;
            for (k, f) in self.filters.iter().enumerate() {
                let z = &mut self.state[k * self.channels + ch];
                let y = f.b0 * x + z[0];
                z[0] = f.b1 * x - f.a1 * y + z[1];
                z[1] = f.b2 * x - f.a2 * y;
                x = y;
            }
            *s = (x * vol * 32767.0).clamp(-32768.0, 32767.0) as i16;
        }
        ((energy / data.len().max(1) as f64).sqrt() as f32 * 3.2).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudness(gains: [i8; 10], freq: f32) -> f32 {
        let mut eq = Equalizer::new(44100, 1);
        eq.set(&gains);
        let mut d: Vec<i16> = (0..44100).map(|i| ((std::f32::consts::TAU * freq * i as f32 / 44100.0).sin() * 3000.0) as i16).collect();
        eq.process(&mut d, 100);
        d[22050..].iter().map(|&s| (s as f32).abs()).sum()
    }

    #[test]
    fn bass_preset_favours_bass() {
        let flat = loudness([0; 10], 62.0) / loudness([0; 10], 4000.0);
        let bass = loudness(PRESETS[1].1, 62.0) / loudness(PRESETS[1].1, 4000.0);
        assert!(bass > flat * 2.0, "{bass} {flat}");
    }

    #[test]
    fn volume_zero_is_silent() {
        let mut d = vec![10000i16; 100];
        assert!(Equalizer::new(44100, 2).process(&mut d, 0) > 0.5);
        assert!(d.iter().all(|&s| s == 0));
    }
}
