// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Shared arithmetic for the spike kernel.
//!
//! Every backend uses these macros so the only difference is the vector type.
//! Truncation of a non-negative value uses the 2^23 mantissa trick rather than
//! `floor`, which SSE2 does not have as an instruction. Values in this kernel
//! stay inside `[0, 2048)`, where the trick matches `f32::trunc`.

/// 4-point cubic Hermite, `t` in `0..1`.
#[macro_export]
macro_rules! hermite4 {
    ($ym1:expr, $y0:expr, $y1:expr, $y2:expr, $t:expr, $half:expr, $two:expr, $two_half:expr, $one_half:expr) => {{
        let c0 = $y0;
        let c1 = ($half) * (($y1) - ($ym1));
        let c2 = ($ym1) - ($two_half) * ($y0) + ($two) * ($y1) - ($half) * ($y2);
        let c3 = ($half) * (($y2) - ($ym1)) + ($one_half) * (($y0) - ($y1));
        (((c3 * ($t) + c2) * ($t) + c1) * ($t) + c0)
    }};
}

/// `tan(pi * x)` polynomial used as the SVF `g` coefficient. Accurate enough
/// for a library comparison; every backend evaluates the same expression.
#[macro_export]
macro_rules! tan_pi_poly {
    ($x:expr, $pi:expr, $one:expr, $third:expr, $two_15:expr, $seventeen:expr) => {{
        let z = ($x) * ($pi);
        let z2 = z * z;
        z * (($one) + z2 * (($third) + z2 * (($two_15) + z2 * ($seventeen))))
    }};
}

/// One sample of a Cytomic/Zavalishin state-variable lowpass.
/// Returns `(ic1eq, ic2eq, lowpass)`.
#[macro_export]
macro_rules! svf_lp {
    ($osc:expr, $cutoff:expr, $res:expr, $ic1:expr, $ic2:expr, $one:expr, $two:expr, $pi:expr, $third:expr, $two_15:expr, $seventeen:expr) => {{
        let g = $crate::tan_pi_poly!($cutoff, $pi, $one, $third, $two_15, $seventeen);
        let k = ($two) * (($one) - ($res));
        let a1 = ($one) / (($one) + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = ($osc) - ($ic2);
        let v1 = a1 * ($ic1) + a2 * v3;
        let v2 = ($ic2) + a2 * ($ic1) + a3 * v3;
        (($two) * v1 - ($ic1), ($two) * v2 - ($ic2), v2)
    }};
}
