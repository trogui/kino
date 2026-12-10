#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EccLevel {
    L,
    M,
    Q,
    H,
}

impl EccLevel {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "L" => Self::L,
            "Q" => Self::Q,
            "H" => Self::H,
            _ => Self::M,
        }
    }

    fn format_bits(self) -> u16 {
        match self {
            Self::L => 0b01,
            Self::M => 0b00,
            Self::Q => 0b11,
            Self::H => 0b10,
        }
    }

    fn idx(self) -> usize {
        match self {
            Self::L => 0,
            Self::M => 1,
            Self::Q => 2,
            Self::H => 3,
        }
    }
}

#[derive(Clone, Copy)]
struct VersionSpec {
    version: usize,
    total_codewords: usize,
    ec_per_block: [usize; 4],
    num_blocks: [usize; 4],
}

const VERSIONS: [VersionSpec; 10] = [
    VersionSpec { version: 1, total_codewords: 26, ec_per_block: [7, 10, 13, 17], num_blocks: [1, 1, 1, 1] },
    VersionSpec { version: 2, total_codewords: 44, ec_per_block: [10, 16, 22, 28], num_blocks: [1, 1, 1, 1] },
    VersionSpec { version: 3, total_codewords: 70, ec_per_block: [15, 26, 18, 22], num_blocks: [1, 1, 2, 2] },
    VersionSpec { version: 4, total_codewords: 100, ec_per_block: [20, 18, 26, 16], num_blocks: [1, 2, 2, 4] },
    VersionSpec { version: 5, total_codewords: 134, ec_per_block: [26, 24, 18, 22], num_blocks: [1, 2, 4, 4] },
    VersionSpec { version: 6, total_codewords: 172, ec_per_block: [18, 16, 24, 28], num_blocks: [2, 4, 4, 4] },
    VersionSpec { version: 7, total_codewords: 196, ec_per_block: [20, 18, 18, 26], num_blocks: [2, 4, 6, 5] },
    VersionSpec { version: 8, total_codewords: 242, ec_per_block: [24, 22, 22, 26], num_blocks: [2, 4, 6, 6] },
    VersionSpec { version: 9, total_codewords: 292, ec_per_block: [30, 22, 20, 24], num_blocks: [2, 5, 8, 8] },
    VersionSpec { version: 10, total_codewords: 346, ec_per_block: [18, 26, 24, 28], num_blocks: [4, 5, 8, 8] },
];

const ALIGNMENT: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

pub struct QrMatrix {
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }
}

pub fn encode_qr(data: &[u8], ecc: EccLevel) -> Result<QrMatrix, String> {
    let eidx = ecc.idx();
    let spec = VERSIONS
        .iter()
        .find(|v| {
            let data_cw = v.total_codewords - v.ec_per_block[eidx] * v.num_blocks[eidx];
            let cc_bits = if v.version <= 9 { 8 } else { 16 };
            let needed_bits = 4 + cc_bits + data.len() * 8;
            needed_bits <= data_cw * 8
        })
        .ok_or_else(|| format!("QR payload too long ({} bytes, max supported is Version 10)", data.len()))?;

    let version = spec.version;
    let size = version * 4 + 17;
    let ec_len = spec.ec_per_block[eidx];
    let n_blocks = spec.num_blocks[eidx];
    let total_data_cw = spec.total_codewords - ec_len * n_blocks;

    let mut bits: Vec<bool> = Vec::with_capacity(total_data_cw * 8);
    push_bits(&mut bits, 0b0100, 4);
    let cc_bits = if version <= 9 { 8 } else { 16 };
    push_bits(&mut bits, data.len() as u32, cc_bits);
    for &b in data {
        push_bits(&mut bits, b as u32, 8);
    }
    let cap_bits = total_data_cw * 8;
    let term = (cap_bits - bits.len()).min(4);
    push_bits(&mut bits, 0, term);
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut data_cw = Vec::with_capacity(total_data_cw);
    for chunk in bits.chunks_exact(8) {
        let mut byte = 0u8;
        for &bit in chunk {
            byte = (byte << 1) | u8::from(bit);
        }
        data_cw.push(byte);
    }
    let mut pad_idx = 0usize;
    while data_cw.len() < total_data_cw {
        data_cw.push(if pad_idx % 2 == 0 { 0xEC } else { 0x11 });
        pad_idx += 1;
    }

    let short_blocks = n_blocks - (spec.total_codewords % n_blocks);
    let short_block_total = spec.total_codewords / n_blocks;
    let short_data_len = short_block_total - ec_len;

    let rs_gen = rs_generator(ec_len);
    let mut blocks_data: Vec<Vec<u8>> = Vec::with_capacity(n_blocks);
    let mut blocks_ec: Vec<Vec<u8>> = Vec::with_capacity(n_blocks);
    let mut offset = 0usize;
    for b in 0..n_blocks {
        let dlen = short_data_len + usize::from(b >= short_blocks);
        let slice = &data_cw[offset..offset + dlen];
        offset += dlen;
        blocks_ec.push(rs_remainder(slice, &rs_gen));
        blocks_data.push(slice.to_vec());
    }

    let mut interleaved = Vec::with_capacity(spec.total_codewords);
    let max_dlen = short_data_len + usize::from(short_blocks < n_blocks);
    for i in 0..max_dlen {
        for blk in &blocks_data {
            if i < blk.len() {
                interleaved.push(blk[i]);
            }
        }
    }
    for i in 0..ec_len {
        for blk in &blocks_ec {
            interleaved.push(blk[i]);
        }
    }

    let mut base_modules = vec![false; size * size];
    let mut is_func = vec![false; size * size];
    draw_function_patterns(version, size, &mut base_modules, &mut is_func);
    draw_codewords(size, &interleaved, &mut base_modules, &is_func);

    let mut best_modules = base_modules.clone();
    let mut best_penalty = u32::MAX;
    for mask in 0..8u8 {
        let mut cand = base_modules.clone();
        apply_mask(size, mask, &mut cand, &is_func);
        draw_format_bits(size, ecc, mask, &mut cand, &mut is_func);
        if version >= 7 {
            draw_version_bits(version, size, &mut cand, &mut is_func);
        }
        let pen = penalty_score(size, &cand);
        if pen < best_penalty {
            best_penalty = pen;
            best_modules = cand;
        }
    }

    Ok(QrMatrix {
        size,
        modules: best_modules,
    })
}

pub fn qr_to_svg_path(
    value: &str,
    ecc: &str,
    quiet_zone: u8,
    width: f64,
    height: f64,
) -> Result<String, String> {
    let mat = encode_qr(value.as_bytes(), EccLevel::parse(ecc))?;
    let qz = quiet_zone as usize;
    let total = (mat.size + qz * 2) as f64;
    let side = width.min(height).max(1.0);
    let cell = side / total;
    let ox = (width - side) * 0.5 + (qz as f64) * cell;
    let oy = (height - side) * 0.5 + (qz as f64) * cell;

    let mut d = String::with_capacity(mat.size * mat.size * 6);
    for y in 0..mat.size {
        let mut x = 0usize;
        while x < mat.size {
            if !mat.get(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < mat.size && mat.get(x, y) {
                x += 1;
            }
            let run = (x - start) as f64;
            let px = ox + (start as f64) * cell;
            let py = oy + (y as f64) * cell;
            let rw = run * cell;
            let rh = cell;
            use std::fmt::Write;
            let _ = write!(
                d,
                "M{:.2} {:.2}h{:.2}v{:.2}h{:.2}Z",
                px, py, rw, rh, -rw
            );
        }
    }
    Ok(d)
}

fn push_bits(out: &mut Vec<bool>, val: u32, len: usize) {
    for i in (0..len).rev() {
        out.push(((val >> i) & 1) != 0);
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    res
}

fn rs_generator(degree: usize) -> Vec<u8> {
    let mut poly = vec![0u8; degree];
    poly[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            poly[j] = gf_mul(poly[j], root);
            if j + 1 < degree {
                poly[j] ^= poly[j + 1];
            }
        }
        root = gf_mul(root, 0x02);
    }
    poly
}

fn rs_remainder(data: &[u8], poly: &[u8]) -> Vec<u8> {
    let degree = poly.len();
    let mut rem = vec![0u8; degree];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        rem[degree - 1] = 0;
        for j in 0..degree {
            rem[j] ^= gf_mul(poly[j], factor);
        }
    }
    rem
}

fn set_func(size: usize, x: usize, y: usize, dark: bool, mods: &mut [bool], func: &mut [bool]) {
    mods[y * size + x] = dark;
    func[y * size + x] = true;
}

fn draw_finder(size: usize, cx: usize, cy: usize, mods: &mut [bool], func: &mut [bool]) {
    for dy in -4isize..=4 {
        for dx in -4isize..=4 {
            let xx = cx as isize + dx;
            let yy = cy as isize + dy;
            if xx >= 0 && xx < size as isize && yy >= 0 && yy < size as isize {
                let dist = dx.abs().max(dy.abs());
                let dark = dist != 2 && dist != 4;
                set_func(size, xx as usize, yy as usize, dark, mods, func);
            }
        }
    }
}

fn draw_alignment(size: usize, cx: usize, cy: usize, mods: &mut [bool], func: &mut [bool]) {
    for dy in -2isize..=2 {
        for dx in -2isize..=2 {
            let xx = (cx as isize + dx) as usize;
            let yy = (cy as isize + dy) as usize;
            let dist = dx.abs().max(dy.abs());
            set_func(size, xx, yy, dist != 1, mods, func);
        }
    }
}

fn draw_function_patterns(version: usize, size: usize, mods: &mut [bool], func: &mut [bool]) {
    for i in 0..size {
        set_func(size, 6, i, i % 2 == 0, mods, func);
        set_func(size, i, 6, i % 2 == 0, mods, func);
    }

    draw_finder(size, 3, 3, mods, func);
    draw_finder(size, size - 4, 3, mods, func);
    draw_finder(size, 3, size - 4, mods, func);

    let pos = ALIGNMENT[version - 1];
    let last = pos.len();
    for (i, &py) in pos.iter().enumerate() {
        for (j, &px) in pos.iter().enumerate() {
            let on_finder = (i == 0 && j == 0)
                || (i == 0 && j + 1 == last)
                || (i + 1 == last && j == 0);
            if !on_finder {
                draw_alignment(size, px, py, mods, func);
            }
        }
    }

    draw_format_bits(size, EccLevel::M, 0, mods, func);
    if version >= 7 {
        draw_version_bits(version, size, mods, func);
    }
}

fn draw_format_bits(size: usize, ecc: EccLevel, mask: u8, mods: &mut [bool], func: &mut [bool]) {
    let data = (ecc.format_bits() << 3) | (mask as u16);
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    let bits = ((data << 10) | rem) ^ 0x5412;

    for i in 0..=5 {
        set_func(size, 8, i, ((bits >> i) & 1) != 0, mods, func);
    }
    set_func(size, 8, 7, ((bits >> 6) & 1) != 0, mods, func);
    set_func(size, 8, 8, ((bits >> 7) & 1) != 0, mods, func);
    set_func(size, 7, 8, ((bits >> 8) & 1) != 0, mods, func);
    for i in 9..15 {
        set_func(size, 14 - i, 8, ((bits >> i) & 1) != 0, mods, func);
    }

    for i in 0..8 {
        set_func(size, size - 1 - i, 8, ((bits >> i) & 1) != 0, mods, func);
    }
    for i in 8..15 {
        set_func(size, 8, size - 15 + i, ((bits >> i) & 1) != 0, mods, func);
    }
    set_func(size, 8, size - 8, true, mods, func);
}

fn draw_version_bits(version: usize, size: usize, mods: &mut [bool], func: &mut [bool]) {
    let mut rem = version as u32;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    let bits = ((version as u32) << 12) | rem;
    for i in 0..18 {
        let bit = ((bits >> i) & 1) != 0;
        let a = size - 11 + (i % 3);
        let b = i / 3;
        set_func(size, a, b, bit, mods, func);
        set_func(size, b, a, bit, mods, func);
    }
}

fn draw_codewords(size: usize, codewords: &[u8], mods: &mut [bool], func: &[bool]) {
    let mut bit_idx = 0usize;
    let total_bits = codewords.len() * 8;
    let mut right = size as isize - 1;
    let mut upward = true;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for vert in 0..size {
            let y = if upward { size - 1 - vert } else { vert };
            for dx in 0..2 {
                let x = (right - dx) as usize;
                if !func[y * size + x] {
                    let dark = if bit_idx < total_bits {
                        ((codewords[bit_idx >> 3] >> (7 - (bit_idx & 7))) & 1) != 0
                    } else {
                        false
                    };
                    mods[y * size + x] = dark;
                    bit_idx += 1;
                }
            }
        }
        right -= 2;
        upward = !upward;
    }
}

fn apply_mask(size: usize, mask: u8, mods: &mut [bool], func: &[bool]) {
    for y in 0..size {
        for x in 0..size {
            if func[y * size + x] {
                continue;
            }
            let invert = match mask {
                0 => (x + y) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (x + y) % 3 == 0,
                4 => (x / 3 + y / 2) % 2 == 0,
                5 => (x * y) % 2 + (x * y) % 3 == 0,
                6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
                7 => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
                _ => false,
            };
            if invert {
                mods[y * size + x] = !mods[y * size + x];
            }
        }
    }
}

fn penalty_score(size: usize, mods: &[bool]) -> u32 {
    let mut score = 0u32;
    let get = |x: usize, y: usize| mods[y * size + x];

    for y in 0..size {
        let mut run_color = get(0, y);
        let mut run_len = 1u32;
        for x in 1..size {
            let c = get(x, y);
            if c == run_color {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    score += 3 + (run_len - 5);
                }
                run_color = c;
                run_len = 1;
            }
        }
        if run_len >= 5 {
            score += 3 + (run_len - 5);
        }
    }
    for x in 0..size {
        let mut run_color = get(x, 0);
        let mut run_len = 1u32;
        for y in 1..size {
            let c = get(x, y);
            if c == run_color {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    score += 3 + (run_len - 5);
                }
                run_color = c;
                run_len = 1;
            }
        }
        if run_len >= 5 {
            score += 3 + (run_len - 5);
        }
    }

    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let c = get(x, y);
            if c == get(x + 1, y) && c == get(x, y + 1) && c == get(x + 1, y + 1) {
                score += 3;
            }
        }
    }

    let dark = mods.iter().filter(|&&b| b).count();
    let total = size * size;
    let k = ((dark as isize * 20 - total as isize * 10).abs() / total as isize) as u32;
    score += k * 10;
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_url_into_valid_version_2_matrix_and_svg_path() {
        let mat = encode_qr(b"https://example.com", EccLevel::M).unwrap();
        assert_eq!(mat.size, 25);
        assert!(mat.get(0, 0));
        assert!(mat.get(6, 0));
        assert!(mat.get(0, 6));
        assert!(mat.get(24, 0));
        assert!(mat.get(0, 24));
        assert!(!mat.get(7, 7));

        let d = qr_to_svg_path("https://example.com", "M", 2, 240.0, 240.0).unwrap();
        assert!(d.starts_with('M'));
        assert!(d.ends_with('Z'));
    }

    #[test]
    fn encodes_longer_payload_version_7_with_version_bits() {
        let payload = "https://example.com/en/motion-engine-telemetry-showcase?utm_source=showcase-2026&booth=hall8-b42&asset=p204&mode=demo";
        let mat = encode_qr(payload.as_bytes(), EccLevel::M).unwrap();
        assert!(mat.size >= 45);
    }
}
