//! The plain sum a wave spectrum needs: an inverse 2D discrete Fourier
//! transform on a square power-of-two grid, without the 1/N scaling
//! (`out[x] = Σ_k in[k] e^{+2πi k·x / N}`). Iterative radix-2
//! Cooley-Tukey; rows run on every core in fixed blocks, so any thread
//! count gives the same bits.

use rayon::prelude::*;

/// A complex number, `[re, im]`.
pub type Complex = [f32; 2];

/// Twiddles and bit reversal for one size.
#[derive(Clone, Debug)]
pub struct Fft {
    n: usize,
    /// `e^{+2πi j / n}` for `j < n / 2`, in f64 rounded once to f32.
    twiddles: Vec<Complex>,
    reversed: Vec<u32>,
}

impl Fft {
    /// `n` must be a power of two, at least 2.
    pub fn new(n: usize) -> Fft {
        assert!(n >= 2 && n.is_power_of_two(), "FFT size {n}");
        let bits = n.trailing_zeros();
        let twiddles = (0..n / 2)
            .map(|j| {
                let a = std::f64::consts::TAU * j as f64 / n as f64;
                [a.cos() as f32, a.sin() as f32]
            })
            .collect();
        let reversed = (0..n as u32)
            .map(|i| i.reverse_bits() >> (32 - bits))
            .collect();
        Fft {
            n,
            twiddles,
            reversed,
        }
    }

    /// In place, on one row of `n` values.
    pub fn row(&self, data: &mut [Complex]) {
        let n = self.n;
        debug_assert_eq!(data.len(), n);
        for i in 0..n {
            let j = self.reversed[i] as usize;
            if j > i {
                data.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for j in 0..len / 2 {
                    let w = self.twiddles[j * step];
                    let a = data[start + j];
                    let b = data[start + j + len / 2];
                    let t = [w[0] * b[0] - w[1] * b[1], w[0] * b[1] + w[1] * b[0]];
                    data[start + j] = [a[0] + t[0], a[1] + t[1]];
                    data[start + j + len / 2] = [a[0] - t[0], a[1] - t[1]];
                }
            }
            len <<= 1;
        }
    }

    /// In place, on an `n` × `n` grid stored row by row (`x + z * n`).
    pub fn grid(&self, data: &mut [Complex]) {
        let n = self.n;
        debug_assert_eq!(data.len(), n * n);
        data.par_chunks_mut(n).for_each(|r| self.row(r));
        let mut t = transpose(data, n);
        t.par_chunks_mut(n).for_each(|r| self.row(r));
        data.copy_from_slice(&transpose(&t, n));
    }
}

fn transpose(data: &[Complex], n: usize) -> Vec<Complex> {
    let mut out = vec![[0.0; 2]; n * n];
    out.par_chunks_mut(n).enumerate().for_each(|(x, col)| {
        for (z, v) in col.iter_mut().enumerate() {
            *v = data[x + z * n];
        }
    });
    out
}
