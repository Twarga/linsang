use crate::{err, Result};
use half::f16;
use serde::Serialize;

#[derive(Debug)]
pub struct Probe {
    pub in_dim: usize,
    pub out_dim: usize,
    pub temperature: f32,
    pub labels: Vec<String>,
    weights: Vec<f32>,
    bias: Vec<f32>,
}
#[derive(Debug, Serialize)]
pub struct ProbePrediction {
    pub label: String,
    pub index: usize,
    pub confidence: f32,
    pub probabilities: Vec<f32>,
}

impl Probe {
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        let bad = || err("invalid LPRB header, dimensions or length");
        let h = data.get(..24).ok_or_else(bad)?;
        if &h[..8] != b"LPRB\0\0\0\x01" {
            return Err(bad());
        }
        let word = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()) as usize;
        let (in_dim, out_dim) = (word(&h[8..12]), word(&h[12..16]));
        let temperature = f32::from_le_bytes(h[16..20].try_into().unwrap());
        if !temperature.is_finite() || temperature <= 0. {
            return Err(err("invalid temperature"));
        }
        let count = in_dim.checked_mul(out_dim).ok_or_else(bad)?;
        let end = count
            .checked_add(out_dim)
            .and_then(|n| n.checked_mul(2))
            .and_then(|n| n.checked_add(24))
            .ok_or_else(bad)?;
        if count == 0 || end.checked_add(word(&h[20..])) != Some(data.len()) {
            return Err(bad());
        }
        let labels: Vec<String> = serde_json::from_slice(&data[end..])?;
        if labels.len() != out_dim {
            return Err(bad());
        }
        let mut weights: Vec<_> = data[24..end]
            .chunks_exact(2)
            .map(|b| f16::from_le_bytes([b[0], b[1]]).to_f32())
            .collect();
        if weights.iter().any(|x| !x.is_finite()) {
            return Err(err("nonfinite probe"));
        }
        let bias = weights.split_off(count);
        Ok(Self {
            in_dim,
            out_dim,
            temperature,
            labels,
            weights,
            bias,
        })
    }
    pub fn classify(&self, input: &[f32]) -> Result<ProbePrediction> {
        if input.len() != self.in_dim || input.iter().any(|x| !x.is_finite()) {
            return Err(err("invalid embedding dimension or value"));
        }
        let mut scores: Vec<_> = self
            .weights
            .chunks_exact(self.in_dim)
            .zip(&self.bias)
            .map(|(row, b)| {
                row.iter()
                    .zip(input)
                    .fold(*b as f64, |s, (w, x)| s + *w as f64 * *x as f64)
                    / self.temperature as f64
            })
            .collect();
        let index = (0..scores.len())
            .max_by(|&a, &b| scores[a].total_cmp(&scores[b]))
            .unwrap();
        let peak = scores[index];
        for s in &mut scores {
            *s = (*s - peak).exp()
        }
        let sum: f64 = scores.iter().sum();
        let probabilities: Vec<_> = scores.iter().map(|x| (x / sum) as f32).collect();
        Ok(ProbePrediction {
            label: self.labels[index].clone(),
            index,
            confidence: probabilities[index],
            probabilities,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(t: f32) -> Vec<u8> {
        let mut v = b"LPRB\0\0\0\x01".to_vec();
        for n in [2, 2, t.to_bits(), 9] {
            v.extend(n.to_le_bytes())
        }
        for n in [1., 0., 0., 1., 0., 1.] {
            v.extend(f16::from_f32(n).to_le_bytes())
        }
        v.extend(br#"["a","b"]"#);
        v
    }
    #[test]
    fn round_trip() {
        let p = Probe::from_bytes(&fixture(2.)).unwrap();
        let r = p.classify(&[1., 2.]).unwrap();
        assert_eq!(r.label, "b");
        assert!((r.confidence - 0.7310586).abs() < 1e-6);
        assert!(p.classify(&[1.]).is_err())
    }
    #[test]
    fn corruption() {
        let v = fixture(1.);
        for i in 0..v.len() {
            assert!(Probe::from_bytes(&v[..i]).is_err())
        }
        for i in [0, 8, 12, 20, 36] {
            let mut b = v.clone();
            b[i] ^= 255;
            assert!(Probe::from_bytes(&b).is_err())
        }
        let mut b = v;
        b.push(0);
        assert!(Probe::from_bytes(&b).is_err())
    }
    #[test]
    fn temperature() {
        for t in [0., -1., f32::NAN, f32::INFINITY] {
            assert!(Probe::from_bytes(&fixture(t)).is_err())
        }
    }
}
