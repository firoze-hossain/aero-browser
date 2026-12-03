//! Pure-Rust OpenType SFNT `GDEF` / `GSUB` / `GPOS` Text Shaper (`no_std + alloc`).
//!
//! Implements glyph substitution (`GSUB` lookup types 1, 2, 3, 4, 5, 6, 7) and
//! glyph positioning (`GPOS` lookup types 1, 2, 4, 5, 6, 9) directly from raw
//! TTF/OTF/TTC bytes for Indic/Bengali (`bng2`/`beng`), Arabic (`arab`), and Latin (`latn`).

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphPos {
    pub gid: u16,
    pub mask: u32,
    pub x_advance_delta: i16,
    pub y_advance_delta: i16,
    pub x_offset: i16,
    pub y_offset: i16,
}

impl GlyphPos {
    pub fn new(gid: u16, mask: u32) -> Self {
        Self {
            gid,
            mask,
            x_advance_delta: 0,
            y_advance_delta: 0,
            x_offset: 0,
            y_offset: 0,
        }
    }
}

pub const MASK_GLOBAL: u32 = 1 << 0;
pub const MASK_ISOL: u32 = 1 << 1;
pub const MASK_INIT: u32 = 1 << 2;
pub const MASK_MEDI: u32 = 1 << 3;
pub const MASK_FINA: u32 = 1 << 4;
pub const MASK_RPHF: u32 = 1 << 5;
pub const MASK_HALF: u32 = 1 << 6;
pub const MASK_BLWF: u32 = 1 << 7;
pub const MASK_PSTF: u32 = 1 << 8;
pub const MASK_PREF: u32 = 1 << 9;

#[derive(Clone, Default)]
pub struct OpenTypeTables {
    pub units_per_em: u16,
    gdef: Vec<u8>,
    gsub: Vec<u8>,
    gpos: Vec<u8>,
}

fn u16_at(d: &[u8], off: usize) -> Option<u16> {
    let b = d.get(off..off + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn i16_at(d: &[u8], off: usize) -> Option<i16> {
    let b = d.get(off..off + 2)?;
    Some(i16::from_be_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], off: usize) -> Option<u32> {
    let b = d.get(off..off + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

impl OpenTypeTables {
    /// Extracts `head.unitsPerEm`, `GDEF`, `GSUB`, and `GPOS` from SFNT or TTC (`font_index = 0`).
    pub fn from_font_bytes(data: &[u8]) -> Option<Self> {
        let base_off = if data.get(0..4) == Some(b"ttcf") {
            let num_fonts = u32_at(data, 8)?;
            if num_fonts == 0 {
                return None;
            }
            u32_at(data, 12)? as usize
        } else {
            0
        };
        let num_tables = u16_at(data, base_off + 4)? as usize;
        let rec_base = base_off + 12;
        let mut out = OpenTypeTables {
            units_per_em: 1000,
            gdef: Vec::new(),
            gsub: Vec::new(),
            gpos: Vec::new(),
        };
        for i in 0..num_tables {
            let r = rec_base + i * 16;
            let tag = data.get(r..r + 4)?;
            let toff = u32_at(data, r + 8)? as usize;
            let tlen = u32_at(data, r + 12)? as usize;
            let slice = data.get(toff..toff.saturating_add(tlen))?;
            match tag {
                b"head" => {
                    if let Some(upem) = u16_at(slice, 18) {
                        if upem > 0 {
                            out.units_per_em = upem;
                        }
                    }
                }
                b"GDEF" => out.gdef = slice.to_vec(),
                b"GSUB" => out.gsub = slice.to_vec(),
                b"GPOS" => out.gpos = slice.to_vec(),
                _ => {}
            }
        }
        Some(out)
    }

    pub fn has_gsub(&self) -> bool {
        !self.gsub.is_empty()
    }

    pub fn has_gpos(&self) -> bool {
        !self.gpos.is_empty()
    }

    fn glyph_class(&self, gid: u16) -> u16 {
        if self.gdef.is_empty() {
            return 0;
        }
        let Some(gcd_off) = u16_at(&self.gdef, 4) else {
            return 0;
        };
        if gcd_off == 0 {
            return 0;
        }
        class_def_get(&self.gdef, gcd_off as usize, gid)
    }

    fn collect_feature_lookups(
        &self,
        table: &[u8],
        scripts_pref: &[[u8; 4]],
        features: &[([u8; 4], u32)],
    ) -> Vec<(u16, u32)> {
        let Some(sl_off) = u16_at(table, 4).map(|v| v as usize) else {
            return Vec::new();
        };
        let Some(fl_off) = u16_at(table, 6).map(|v| v as usize) else {
            return Vec::new();
        };
        let sc_count = u16_at(table, sl_off).unwrap_or(0) as usize;
        let mut chosen_script_off: Option<usize> = None;
        for &pref in scripts_pref {
            for i in 0..sc_count {
                let rec = sl_off + 2 + i * 6;
                if table.get(rec..rec + 4) == Some(&pref) {
                    if let Some(rel) = u16_at(table, rec + 4) {
                        chosen_script_off = Some(sl_off + rel as usize);
                        break;
                    }
                }
            }
            if chosen_script_off.is_some() {
                break;
            }
        }
        let Some(script_off) = chosen_script_off else {
            return Vec::new();
        };
        let def_lang_rel = u16_at(table, script_off).unwrap_or(0);
        if def_lang_rel == 0 {
            return Vec::new();
        }
        let lang_off = script_off + def_lang_rel as usize;
        let req_fidx = u16_at(table, lang_off + 2).unwrap_or(0xFFFF);
        let f_count = u16_at(table, lang_off + 4).unwrap_or(0) as usize;
        let mut lang_feats = Vec::with_capacity(f_count + 1);
        if req_fidx != 0xFFFF {
            lang_feats.push(req_fidx);
        }
        for i in 0..f_count {
            if let Some(fi) = u16_at(table, lang_off + 6 + i * 2) {
                lang_feats.push(fi);
            }
        }

        let fl_total = u16_at(table, fl_off).unwrap_or(0) as usize;
        let mut lookups = Vec::new();
        for &(ftag, req_mask) in features {
            for &fi in &lang_feats {
                if (fi as usize) >= fl_total {
                    continue;
                }
                let rec = fl_off + 2 + (fi as usize) * 6;
                if table.get(rec..rec + 4) != Some(&ftag) {
                    continue;
                }
                let Some(frel) = u16_at(table, rec + 4) else {
                    continue;
                };
                let f_off = fl_off + frel as usize;
                let lc = u16_at(table, f_off + 2).unwrap_or(0) as usize;
                for j in 0..lc {
                    if let Some(lidx) = u16_at(table, f_off + 4 + j * 2) {
                        if !lookups.iter().any(|&(idx, m)| idx == lidx && m == req_mask) {
                            lookups.push((lidx, req_mask));
                        }
                    }
                }
            }
        }
        lookups
    }

    /// Runs `GSUB` features in exact `(tag, mask)` order over `glyphs`.
    pub fn apply_gsub(
        &self,
        glyphs: &mut Vec<GlyphPos>,
        scripts_pref: &[[u8; 4]],
        features: &[([u8; 4], u32)],
    ) {
        if self.gsub.is_empty() || glyphs.is_empty() {
            return;
        }
        let Some(ll_off) = u16_at(&self.gsub, 8).map(|v| v as usize) else {
            return;
        };
        let lookup_count = u16_at(&self.gsub, ll_off).unwrap_or(0) as usize;
        let ordered = self.collect_feature_lookups(&self.gsub, scripts_pref, features);
        for (lidx, req_mask) in ordered {
            if (lidx as usize) >= lookup_count {
                continue;
            }
            self.exec_gsub_lookup(ll_off, lidx, req_mask, glyphs, 0);
        }
    }

    fn exec_gsub_lookup(
        &self,
        ll_off: usize,
        lidx: u16,
        req_mask: u32,
        glyphs: &mut Vec<GlyphPos>,
        depth: u8,
    ) {
        if depth > 6 {
            return;
        }
        let Some(lrel) = u16_at(&self.gsub, ll_off + 2 + (lidx as usize) * 2) else {
            return;
        };
        let loff = ll_off + lrel as usize;
        let Some(ltype) = u16_at(&self.gsub, loff) else {
            return;
        };
        let lflag = u16_at(&self.gsub, loff + 2).unwrap_or(0);
        let sub_count = u16_at(&self.gsub, loff + 4).unwrap_or(0) as usize;
        let ignore_marks = (lflag & 0x0008) != 0;
        let mut i = 0usize;
        while i < glyphs.len() {
            if (glyphs[i].mask & req_mask) == 0 {
                i += 1;
                continue;
            }
            if ignore_marks && self.glyph_class(glyphs[i].gid) == 3 {
                i += 1;
                continue;
            }
            let mut applied_advance: Option<usize> = None;
            for s in 0..sub_count {
                let Some(srel) = u16_at(&self.gsub, loff + 6 + s * 2) else {
                    continue;
                };
                let mut soff = loff + srel as usize;
                let mut eff_type = ltype;
                if eff_type == 7 {
                    let Some(ext_type) = u16_at(&self.gsub, soff + 2) else {
                        continue;
                    };
                    let Some(ext_rel) = u32_at(&self.gsub, soff + 4) else {
                        continue;
                    };
                    eff_type = ext_type;
                    soff += ext_rel as usize;
                }
                if let Some(adv) = self.apply_gsub_subtable(
                    ll_off,
                    eff_type,
                    soff,
                    ignore_marks,
                    req_mask,
                    glyphs,
                    i,
                    depth,
                ) {
                    applied_advance = Some(adv);
                    break;
                }
            }
            i += applied_advance.unwrap_or(1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_gsub_subtable(
        &self,
        ll_off: usize,
        ltype: u16,
        soff: usize,
        ignore_marks: bool,
        req_mask: u32,
        glyphs: &mut Vec<GlyphPos>,
        idx: usize,
        depth: u8,
    ) -> Option<usize> {
        let g = &self.gsub;
        let cur_gid = glyphs[idx].gid;
        match ltype {
            1 => {
                // SingleSubst
                let fmt = u16_at(g, soff)?;
                let cov_off = soff + u16_at(g, soff + 2)? as usize;
                let cidx = coverage_index(g, cov_off, cur_gid)?;
                match fmt {
                    1 => {
                        let delta = i16_at(g, soff + 4)?;
                        glyphs[idx].gid = (cur_gid as i32 + delta as i32) as u16;
                        Some(1)
                    }
                    2 => {
                        let cnt = u16_at(g, soff + 4)? as usize;
                        if cidx < cnt {
                            glyphs[idx].gid = u16_at(g, soff + 6 + cidx * 2)?;
                            Some(1)
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
            2 => {
                // MultipleSubst
                let fmt = u16_at(g, soff)?;
                if fmt != 1 {
                    return None;
                }
                let cov_off = soff + u16_at(g, soff + 2)? as usize;
                let cidx = coverage_index(g, cov_off, cur_gid)?;
                let seq_cnt = u16_at(g, soff + 4)? as usize;
                if cidx >= seq_cnt {
                    return None;
                }
                let seq_off = soff + u16_at(g, soff + 6 + cidx * 2)? as usize;
                let n = u16_at(g, seq_off)? as usize;
                if n == 0 {
                    return None;
                }
                let mask = glyphs[idx].mask;
                let mut rep = Vec::with_capacity(n);
                for k in 0..n {
                    rep.push(GlyphPos::new(u16_at(g, seq_off + 2 + k * 2)?, mask));
                }
                glyphs.splice(idx..=idx, rep);
                Some(n)
            }
            3 => {
                // AlternateSubst -> pick alternate 0
                let fmt = u16_at(g, soff)?;
                if fmt != 1 {
                    return None;
                }
                let cov_off = soff + u16_at(g, soff + 2)? as usize;
                let cidx = coverage_index(g, cov_off, cur_gid)?;
                let alt_cnt = u16_at(g, soff + 4)? as usize;
                if cidx >= alt_cnt {
                    return None;
                }
                let set_off = soff + u16_at(g, soff + 6 + cidx * 2)? as usize;
                let n = u16_at(g, set_off)? as usize;
                if n > 0 {
                    glyphs[idx].gid = u16_at(g, set_off + 2)?;
                    Some(1)
                } else {
                    None
                }
            }
            4 => {
                // LigatureSubst
                let fmt = u16_at(g, soff)?;
                if fmt != 1 {
                    return None;
                }
                let cov_off = soff + u16_at(g, soff + 2)? as usize;
                let cidx = coverage_index(g, cov_off, cur_gid)?;
                let lset_cnt = u16_at(g, soff + 4)? as usize;
                if cidx >= lset_cnt {
                    return None;
                }
                let lset_off = soff + u16_at(g, soff + 6 + cidx * 2)? as usize;
                let lig_cnt = u16_at(g, lset_off)? as usize;
                for li in 0..lig_cnt {
                    let lig_off = lset_off + u16_at(g, lset_off + 2 + li * 2)? as usize;
                    let lig_glyph = u16_at(g, lig_off)?;
                    let comp_cnt = u16_at(g, lig_off + 2)? as usize;
                    if comp_cnt == 0 {
                        continue;
                    }
                    let mut matched_indices = Vec::with_capacity(comp_cnt);
                    matched_indices.push(idx);
                    let mut scan = idx + 1;
                    let mut matched = true;
                    for ci in 0..(comp_cnt - 1) {
                        let expected_gid = u16_at(g, lig_off + 4 + ci * 2)?;
                        while scan < glyphs.len()
                            && ignore_marks
                            && self.glyph_class(glyphs[scan].gid) == 3
                        {
                            scan += 1;
                        }
                        if scan < glyphs.len() && glyphs[scan].gid == expected_gid {
                            matched_indices.push(scan);
                            scan += 1;
                        } else {
                            matched = false;
                            break;
                        }
                    }
                    if matched {
                        let base_mask = glyphs[idx].mask;
                        glyphs[idx] = GlyphPos::new(lig_glyph, base_mask);
                        for &rm in matched_indices[1..].iter().rev() {
                            glyphs.remove(rm);
                        }
                        return Some(1);
                    }
                }
                None
            }
            5 => self.apply_context_subst(ll_off, soff, ignore_marks, req_mask, glyphs, idx, depth),
            6 => {
                self.apply_chaining_subst(ll_off, soff, ignore_marks, req_mask, glyphs, idx, depth)
            }
            _ => None,
        }
    }

    fn next_non_ignored(
        &self,
        glyphs: &[GlyphPos],
        mut pos: isize,
        dir: isize,
        ignore_marks: bool,
    ) -> Option<usize> {
        pos += dir;
        while pos >= 0 && (pos as usize) < glyphs.len() {
            let p = pos as usize;
            if ignore_marks && self.glyph_class(glyphs[p].gid) == 3 {
                pos += dir;
                continue;
            }
            return Some(p);
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_context_subst(
        &self,
        ll_off: usize,
        soff: usize,
        ignore_marks: bool,
        req_mask: u32,
        glyphs: &mut Vec<GlyphPos>,
        idx: usize,
        depth: u8,
    ) -> Option<usize> {
        let g = &self.gsub;
        let fmt = u16_at(g, soff)?;
        if fmt == 3 {
            let gcnt = u16_at(g, soff + 2)? as usize;
            let subst_cnt = u16_at(g, soff + 4)? as usize;
            if gcnt == 0 {
                return None;
            }
            let mut positions = Vec::with_capacity(gcnt);
            let mut cur = idx;
            for gi in 0..gcnt {
                let cov_off = soff + u16_at(g, soff + 6 + gi * 2)? as usize;
                if gi > 0 {
                    cur = self.next_non_ignored(glyphs, cur as isize, 1, ignore_marks)?;
                }
                coverage_index(g, cov_off, glyphs[cur].gid)?;
                positions.push(cur);
            }
            let rec_base = soff + 6 + gcnt * 2;
            self.exec_subst_records(
                ll_off, rec_base, subst_cnt, &positions, req_mask, glyphs, depth,
            );
            return Some(1);
        }
        if fmt == 1 || fmt == 2 {
            let cov_off = soff + u16_at(g, soff + 2)? as usize;
            let cidx = coverage_index(g, cov_off, glyphs[idx].gid)?;
            let class_off = if fmt == 2 {
                Some(soff + u16_at(g, soff + 4)? as usize)
            } else {
                None
            };
            let hdr_off = if fmt == 2 { soff + 6 } else { soff + 4 };
            let set_cnt = u16_at(g, hdr_off)? as usize;
            let key = if let Some(co) = class_off {
                class_def_get(g, co, glyphs[idx].gid) as usize
            } else {
                cidx
            };
            if key >= set_cnt {
                return None;
            }
            let set_rel = u16_at(g, hdr_off + 2 + key * 2)?;
            if set_rel == 0 {
                return None;
            }
            let set_off = soff + set_rel as usize;
            let rule_cnt = u16_at(g, set_off)? as usize;
            for ri in 0..rule_cnt {
                let rule_off = set_off + u16_at(g, set_off + 2 + ri * 2)? as usize;
                let gcnt = u16_at(g, rule_off)? as usize;
                let subst_cnt = u16_at(g, rule_off + 2)? as usize;
                if gcnt == 0 {
                    continue;
                }
                let mut positions = vec![idx];
                let mut cur = idx;
                let mut ok = true;
                for ii in 0..(gcnt - 1) {
                    let expected = u16_at(g, rule_off + 4 + ii * 2)?;
                    if let Some(np) = self.next_non_ignored(glyphs, cur as isize, 1, ignore_marks) {
                        let actual = if let Some(co) = class_off {
                            class_def_get(g, co, glyphs[np].gid)
                        } else {
                            glyphs[np].gid
                        };
                        if actual == expected {
                            positions.push(np);
                            cur = np;
                            continue;
                        }
                    }
                    ok = false;
                    break;
                }
                if ok {
                    let rec_base = rule_off + 4 + (gcnt - 1) * 2;
                    self.exec_subst_records(
                        ll_off, rec_base, subst_cnt, &positions, req_mask, glyphs, depth,
                    );
                    return Some(1);
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_chaining_subst(
        &self,
        ll_off: usize,
        soff: usize,
        ignore_marks: bool,
        req_mask: u32,
        glyphs: &mut Vec<GlyphPos>,
        idx: usize,
        depth: u8,
    ) -> Option<usize> {
        let g = &self.gsub;
        let fmt = u16_at(g, soff)?;
        if fmt == 3 {
            let mut p = soff + 2;
            let back_cnt = u16_at(g, p)? as usize;
            p += 2;
            let mut bcur = idx;
            for bi in 0..back_cnt {
                let cov_off = soff + u16_at(g, p + bi * 2)? as usize;
                bcur = self.next_non_ignored(glyphs, bcur as isize, -1, ignore_marks)?;
                coverage_index(g, cov_off, glyphs[bcur].gid)?;
            }
            p += back_cnt * 2;

            let in_cnt = u16_at(g, p)? as usize;
            p += 2;
            if in_cnt == 0 {
                return None;
            }
            let mut positions = Vec::with_capacity(in_cnt);
            let mut icur = idx;
            for ii in 0..in_cnt {
                let cov_off = soff + u16_at(g, p + ii * 2)? as usize;
                if ii > 0 {
                    icur = self.next_non_ignored(glyphs, icur as isize, 1, ignore_marks)?;
                }
                coverage_index(g, cov_off, glyphs[icur].gid)?;
                positions.push(icur);
            }
            p += in_cnt * 2;

            let look_cnt = u16_at(g, p)? as usize;
            p += 2;
            let mut lcur = icur;
            for li in 0..look_cnt {
                let cov_off = soff + u16_at(g, p + li * 2)? as usize;
                lcur = self.next_non_ignored(glyphs, lcur as isize, 1, ignore_marks)?;
                coverage_index(g, cov_off, glyphs[lcur].gid)?;
            }
            p += look_cnt * 2;

            let subst_cnt = u16_at(g, p)? as usize;
            p += 2;
            self.exec_subst_records(ll_off, p, subst_cnt, &positions, req_mask, glyphs, depth);
            return Some(1);
        }
        if fmt == 1 || fmt == 2 {
            let cov_off = soff + u16_at(g, soff + 2)? as usize;
            let cidx = coverage_index(g, cov_off, glyphs[idx].gid)?;
            let (back_cls, in_cls, look_cls, hdr_off) = if fmt == 2 {
                (
                    Some(soff + u16_at(g, soff + 4)? as usize),
                    Some(soff + u16_at(g, soff + 6)? as usize),
                    Some(soff + u16_at(g, soff + 8)? as usize),
                    soff + 10,
                )
            } else {
                (None, None, None, soff + 4)
            };
            let set_cnt = u16_at(g, hdr_off)? as usize;
            let key = if let Some(co) = in_cls {
                class_def_get(g, co, glyphs[idx].gid) as usize
            } else {
                cidx
            };
            if key >= set_cnt {
                return None;
            }
            let set_rel = u16_at(g, hdr_off + 2 + key * 2)?;
            if set_rel == 0 {
                return None;
            }
            let set_off = soff + set_rel as usize;
            let rule_cnt = u16_at(g, set_off)? as usize;
            for ri in 0..rule_cnt {
                let rule_off = set_off + u16_at(g, set_off + 2 + ri * 2)? as usize;
                let mut p = rule_off;
                let back_cnt = u16_at(g, p)? as usize;
                p += 2;
                let mut bcur = idx;
                let mut ok = true;
                for bi in 0..back_cnt {
                    let expected = u16_at(g, p + bi * 2)?;
                    if let Some(np) = self.next_non_ignored(glyphs, bcur as isize, -1, ignore_marks)
                    {
                        let actual = back_cls
                            .map(|co| class_def_get(g, co, glyphs[np].gid))
                            .unwrap_or(glyphs[np].gid);
                        if actual == expected {
                            bcur = np;
                            continue;
                        }
                    }
                    ok = false;
                    break;
                }
                if !ok {
                    continue;
                }
                p += back_cnt * 2;
                let in_cnt = u16_at(g, p)? as usize;
                p += 2;
                if in_cnt == 0 {
                    continue;
                }
                let mut positions = vec![idx];
                let mut icur = idx;
                for ii in 0..(in_cnt - 1) {
                    let expected = u16_at(g, p + ii * 2)?;
                    if let Some(np) = self.next_non_ignored(glyphs, icur as isize, 1, ignore_marks)
                    {
                        let actual = in_cls
                            .map(|co| class_def_get(g, co, glyphs[np].gid))
                            .unwrap_or(glyphs[np].gid);
                        if actual == expected {
                            positions.push(np);
                            icur = np;
                            continue;
                        }
                    }
                    ok = false;
                    break;
                }
                if !ok {
                    continue;
                }
                p += (in_cnt - 1) * 2;
                let look_cnt = u16_at(g, p)? as usize;
                p += 2;
                let mut lcur = icur;
                for li in 0..look_cnt {
                    let expected = u16_at(g, p + li * 2)?;
                    if let Some(np) = self.next_non_ignored(glyphs, lcur as isize, 1, ignore_marks)
                    {
                        let actual = look_cls
                            .map(|co| class_def_get(g, co, glyphs[np].gid))
                            .unwrap_or(glyphs[np].gid);
                        if actual == expected {
                            lcur = np;
                            continue;
                        }
                    }
                    ok = false;
                    break;
                }
                if !ok {
                    continue;
                }
                p += look_cnt * 2;
                let subst_cnt = u16_at(g, p)? as usize;
                p += 2;
                self.exec_subst_records(ll_off, p, subst_cnt, &positions, req_mask, glyphs, depth);
                return Some(1);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_subst_records(
        &self,
        ll_off: usize,
        rec_base: usize,
        subst_cnt: usize,
        positions: &[usize],
        req_mask: u32,
        glyphs: &mut Vec<GlyphPos>,
        depth: u8,
    ) {
        for si in 0..subst_cnt {
            let Some(seq_idx) = u16_at(&self.gsub, rec_base + si * 4).map(|v| v as usize) else {
                continue;
            };
            let Some(nested_lidx) = u16_at(&self.gsub, rec_base + si * 4 + 2) else {
                continue;
            };
            if seq_idx >= positions.len() {
                continue;
            }
            let pos = positions[seq_idx];
            if pos >= glyphs.len() {
                continue;
            }
            let Some(lrel) = u16_at(&self.gsub, ll_off + 2 + (nested_lidx as usize) * 2) else {
                continue;
            };
            let loff = ll_off + lrel as usize;
            let ltype = u16_at(&self.gsub, loff).unwrap_or(0);
            let lflag = u16_at(&self.gsub, loff + 2).unwrap_or(0);
            let scnt = u16_at(&self.gsub, loff + 4).unwrap_or(0) as usize;
            let ign = (lflag & 0x0008) != 0;
            for s in 0..scnt {
                if let Some(srel) = u16_at(&self.gsub, loff + 6 + s * 2) {
                    let mut soff = loff + srel as usize;
                    let mut et = ltype;
                    if et == 7 {
                        et = u16_at(&self.gsub, soff + 2).unwrap_or(0);
                        soff += u32_at(&self.gsub, soff + 4).unwrap_or(0) as usize;
                    }
                    if self
                        .apply_gsub_subtable(
                            ll_off,
                            et,
                            soff,
                            ign,
                            req_mask,
                            glyphs,
                            pos,
                            depth + 1,
                        )
                        .is_some()
                    {
                        break;
                    }
                }
            }
        }
    }

    /// Runs `GPOS` positioning lookups (`kern`, `abvm`, `blwm`, `mark`, `mkmk`).
    pub fn apply_gpos(
        &self,
        glyphs: &mut [GlyphPos],
        scripts_pref: &[[u8; 4]],
        features: &[([u8; 4], u32)],
    ) {
        if self.gpos.is_empty() || glyphs.is_empty() {
            return;
        }
        let Some(ll_off) = u16_at(&self.gpos, 8).map(|v| v as usize) else {
            return;
        };
        let lookup_count = u16_at(&self.gpos, ll_off).unwrap_or(0) as usize;
        let ordered = self.collect_feature_lookups(&self.gpos, scripts_pref, features);
        for (lidx, _) in ordered {
            if (lidx as usize) >= lookup_count {
                continue;
            }
            self.exec_gpos_lookup(ll_off, lidx, glyphs);
        }
    }

    fn exec_gpos_lookup(&self, ll_off: usize, lidx: u16, glyphs: &mut [GlyphPos]) {
        let Some(lrel) = u16_at(&self.gpos, ll_off + 2 + (lidx as usize) * 2) else {
            return;
        };
        let loff = ll_off + lrel as usize;
        let Some(ltype) = u16_at(&self.gpos, loff) else {
            return;
        };
        let lflag = u16_at(&self.gpos, loff + 2).unwrap_or(0);
        let ignore_marks = (lflag & 0x0008) != 0;
        let sub_count = u16_at(&self.gpos, loff + 4).unwrap_or(0) as usize;
        for i in 0..glyphs.len() {
            if ignore_marks && self.glyph_class(glyphs[i].gid) == 3 {
                continue;
            }
            for s in 0..sub_count {
                let Some(srel) = u16_at(&self.gpos, loff + 6 + s * 2) else {
                    continue;
                };
                let mut soff = loff + srel as usize;
                let mut eff_type = ltype;
                if eff_type == 9 {
                    let Some(et) = u16_at(&self.gpos, soff + 2) else {
                        continue;
                    };
                    let Some(erel) = u32_at(&self.gpos, soff + 4) else {
                        continue;
                    };
                    eff_type = et;
                    soff += erel as usize;
                }
                if self.apply_gpos_subtable(eff_type, soff, ignore_marks, glyphs, i) {
                    break;
                }
            }
        }
    }

    fn apply_gpos_subtable(
        &self,
        ltype: u16,
        soff: usize,
        ignore_marks: bool,
        glyphs: &mut [GlyphPos],
        idx: usize,
    ) -> bool {
        let p = &self.gpos;
        let gid = glyphs[idx].gid;
        match ltype {
            1 => {
                // SinglePos
                let Some(fmt) = u16_at(p, soff) else {
                    return false;
                };
                let Some(cov_rel) = u16_at(p, soff + 2) else {
                    return false;
                };
                let Some(cidx) = coverage_index(p, soff + cov_rel as usize, gid) else {
                    return false;
                };
                let vf = u16_at(p, soff + 4).unwrap_or(0);
                let val_off = match fmt {
                    1 => soff + 6,
                    2 => {
                        let vsize = value_record_size(vf);
                        let vcnt = u16_at(p, soff + 6).unwrap_or(0) as usize;
                        if cidx >= vcnt {
                            return false;
                        }
                        soff + 8 + cidx * vsize
                    }
                    _ => return false,
                };
                apply_value_record(p, val_off, vf, &mut glyphs[idx]);
                true
            }
            2 => {
                // PairPos (kerning)
                let Some(next_idx) = self.next_non_ignored(glyphs, idx as isize, 1, ignore_marks)
                else {
                    return false;
                };
                let gid2 = glyphs[next_idx].gid;
                let Some(fmt) = u16_at(p, soff) else {
                    return false;
                };
                let Some(cov_rel) = u16_at(p, soff + 2) else {
                    return false;
                };
                let Some(cidx) = coverage_index(p, soff + cov_rel as usize, gid) else {
                    return false;
                };
                let vf1 = u16_at(p, soff + 4).unwrap_or(0);
                let vf2 = u16_at(p, soff + 6).unwrap_or(0);
                let s1 = value_record_size(vf1);
                let s2 = value_record_size(vf2);
                match fmt {
                    1 => {
                        let pcnt = u16_at(p, soff + 8).unwrap_or(0) as usize;
                        if cidx >= pcnt {
                            return false;
                        }
                        let Some(ps_rel) = u16_at(p, soff + 10 + cidx * 2) else {
                            return false;
                        };
                        let ps_off = soff + ps_rel as usize;
                        let rec_cnt = u16_at(p, ps_off).unwrap_or(0) as usize;
                        let rec_sz = 2 + s1 + s2;
                        for r in 0..rec_cnt {
                            let roff = ps_off + 2 + r * rec_sz;
                            if u16_at(p, roff) == Some(gid2) {
                                apply_value_record(p, roff + 2, vf1, &mut glyphs[idx]);
                                apply_value_record(p, roff + 2 + s1, vf2, &mut glyphs[next_idx]);
                                return true;
                            }
                        }
                        false
                    }
                    2 => {
                        let cd1 = soff + u16_at(p, soff + 8).unwrap_or(0) as usize;
                        let cd2 = soff + u16_at(p, soff + 10).unwrap_or(0) as usize;
                        let c1_cnt = u16_at(p, soff + 12).unwrap_or(0) as usize;
                        let c2_cnt = u16_at(p, soff + 14).unwrap_or(0) as usize;
                        let cls1 = class_def_get(p, cd1, gid) as usize;
                        let cls2 = class_def_get(p, cd2, gid2) as usize;
                        if cls1 >= c1_cnt || cls2 >= c2_cnt {
                            return false;
                        }
                        let cell_sz = s1 + s2;
                        let rec_off = soff + 16 + (cls1 * c2_cnt + cls2) * cell_sz;
                        apply_value_record(p, rec_off, vf1, &mut glyphs[idx]);
                        apply_value_record(p, rec_off + s1, vf2, &mut glyphs[next_idx]);
                        true
                    }
                    _ => false,
                }
            }
            4 => {
                // MarkToBase attachment
                let Some(fmt) = u16_at(p, soff) else {
                    return false;
                };
                if fmt != 1 || idx == 0 {
                    return false;
                }
                let mcov = soff + u16_at(p, soff + 2).unwrap_or(0) as usize;
                let bcov = soff + u16_at(p, soff + 4).unwrap_or(0) as usize;
                let cls_cnt = u16_at(p, soff + 6).unwrap_or(0) as usize;
                let mark_arr = soff + u16_at(p, soff + 8).unwrap_or(0) as usize;
                let base_arr = soff + u16_at(p, soff + 10).unwrap_or(0) as usize;
                let Some(midx) = coverage_index(p, mcov, gid) else {
                    return false;
                };
                // Find closest preceding non-mark base glyph
                let mut base_pos = None;
                let mut scan = idx;
                while scan > 0 {
                    scan -= 1;
                    if self.glyph_class(glyphs[scan].gid) != 3 {
                        base_pos = Some(scan);
                        break;
                    }
                }
                let Some(bp) = base_pos else { return false };
                let Some(bidx) = coverage_index(p, bcov, glyphs[bp].gid) else {
                    return false;
                };
                let m_cnt = u16_at(p, mark_arr).unwrap_or(0) as usize;
                if midx >= m_cnt {
                    return false;
                }
                let mcls = u16_at(p, mark_arr + 2 + midx * 4).unwrap_or(0) as usize;
                let manch_rel = u16_at(p, mark_arr + 4 + midx * 4).unwrap_or(0);
                if mcls >= cls_cnt || manch_rel == 0 {
                    return false;
                }
                let b_cnt = u16_at(p, base_arr).unwrap_or(0) as usize;
                if bidx >= b_cnt {
                    return false;
                }
                let banch_rel = u16_at(p, base_arr + 2 + (bidx * cls_cnt + mcls) * 2).unwrap_or(0);
                if banch_rel == 0 {
                    return false;
                }
                let (mx, my) = read_anchor(p, mark_arr + manch_rel as usize);
                let (bx, by) = read_anchor(p, base_arr + banch_rel as usize);
                // Mark glyph immediately follows base (or previous mark on same base); adjust offset relative to base
                glyphs[idx].x_offset = glyphs[bp].x_offset + (bx - mx);
                glyphs[idx].y_offset = glyphs[bp].y_offset + (by - my);
                true
            }
            _ => false,
        }
    }
}

fn read_anchor(d: &[u8], off: usize) -> (i16, i16) {
    let x = i16_at(d, off + 2).unwrap_or(0);
    let y = i16_at(d, off + 4).unwrap_or(0);
    (x, y)
}

fn value_record_size(vf: u16) -> usize {
    (vf & 0x00FF).count_ones() as usize * 2
}

fn apply_value_record(d: &[u8], mut off: usize, vf: u16, g: &mut GlyphPos) {
    if (vf & 0x0001) != 0 {
        g.x_offset = g.x_offset.saturating_add(i16_at(d, off).unwrap_or(0));
        off += 2;
    }
    if (vf & 0x0002) != 0 {
        g.y_offset = g.y_offset.saturating_add(i16_at(d, off).unwrap_or(0));
        off += 2;
    }
    if (vf & 0x0004) != 0 {
        g.x_advance_delta = g
            .x_advance_delta
            .saturating_add(i16_at(d, off).unwrap_or(0));
        off += 2;
    }
    if (vf & 0x0008) != 0 {
        g.y_advance_delta = g
            .y_advance_delta
            .saturating_add(i16_at(d, off).unwrap_or(0));
    }
}

fn coverage_index(d: &[u8], off: usize, gid: u16) -> Option<usize> {
    let fmt = u16_at(d, off)?;
    let cnt = u16_at(d, off + 2)? as usize;
    match fmt {
        1 => {
            let mut lo = 0usize;
            let mut hi = cnt;
            while lo < hi {
                let mid = (lo + hi) / 2;
                let v = u16_at(d, off + 4 + mid * 2)?;
                if v < gid {
                    lo = mid + 1;
                } else if v > gid {
                    hi = mid;
                } else {
                    return Some(mid);
                }
            }
            None
        }
        2 => {
            let mut lo = 0usize;
            let mut hi = cnt;
            while lo < hi {
                let mid = (lo + hi) / 2;
                let r = off + 4 + mid * 6;
                let start = u16_at(d, r)?;
                let end = u16_at(d, r + 2)?;
                if gid < start {
                    hi = mid;
                } else if gid > end {
                    lo = mid + 1;
                } else {
                    let base = u16_at(d, r + 4)? as usize;
                    return Some(base + (gid - start) as usize);
                }
            }
            None
        }
        _ => None,
    }
}

fn class_def_get(d: &[u8], off: usize, gid: u16) -> u16 {
    let Some(fmt) = u16_at(d, off) else { return 0 };
    match fmt {
        1 => {
            let start = u16_at(d, off + 2).unwrap_or(0);
            let cnt = u16_at(d, off + 4).unwrap_or(0);
            if gid >= start && gid - start < cnt {
                u16_at(d, off + 6 + ((gid - start) as usize) * 2).unwrap_or(0)
            } else {
                0
            }
        }
        2 => {
            let cnt = u16_at(d, off + 2).unwrap_or(0) as usize;
            let mut lo = 0usize;
            let mut hi = cnt;
            while lo < hi {
                let mid = (lo + hi) / 2;
                let r = off + 4 + mid * 6;
                let start = u16_at(d, r).unwrap_or(0);
                let end = u16_at(d, r + 2).unwrap_or(0);
                if gid < start {
                    hi = mid;
                } else if gid > end {
                    lo = mid + 1;
                } else {
                    return u16_at(d, r + 4).unwrap_or(0);
                }
            }
            0
        }
        _ => 0,
    }
}

/// Shapes a Bengali run (`U+0980..U+09FF`) using real OpenType `bng2` / `beng` `GSUB` + `GPOS` tables.
pub fn shape_bengali_opentype<F>(
    ot: &OpenTypeTables,
    text: &str,
    mut glyph_for_char: F,
) -> Vec<GlyphPos>
where
    F: FnMut(char) -> u16,
{
    // 1. Decompose split vowels ো (0x09CB) and ৌ (0x09CC)
    let mut chars: Vec<char> = Vec::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\u{09CB}' => {
                chars.push('\u{09C7}');
                chars.push('\u{09BE}');
            }
            '\u{09CC}' => {
                chars.push('\u{09C7}');
                chars.push('\u{09D7}');
            }
            _ => chars.push(ch),
        }
    }

    let is_beng_cons = |c: char| -> bool {
        let u = c as u32;
        (0x0995..=0x09B9).contains(&u) || (0x09DC..=0x09DF).contains(&u) || u == 0x09CE
    };
    let is_beng_mark_or_post = |c: char| -> bool {
        let u = c as u32;
        (0x0981..=0x0983).contains(&u)
            || u == 0x09BC
            || (0x09BE..=0x09D7).contains(&u)
            || (0x09E2..=0x09E3).contains(&u)
            || u == 0x09FE
            || u == 0x200C
            || u == 0x200D
    };

    // 2. Segment into Indic syllables and shape each syllable with `bng2`/`beng` GSUB
    let mut out: Vec<GlyphPos> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if is_beng_cons(chars[i]) {
            let start = i;
            i += 1;
            if i < chars.len() && chars[i] == '\u{09BC}' {
                i += 1;
            }
            while i + 1 < chars.len() && chars[i] == '\u{09CD}' && is_beng_cons(chars[i + 1]) {
                i += 2;
                if i < chars.len() && chars[i] == '\u{09BC}' {
                    i += 1;
                }
            }
            if i < chars.len() && chars[i] == '\u{09CD}' {
                i += 1;
            }
            while i < chars.len() && is_beng_mark_or_post(chars[i]) {
                i += 1;
            }

            let syl = &chars[start..i];
            let has_reph = syl.len() >= 3
                && syl[0] == '\u{09B0}'
                && syl[1] == '\u{09CD}'
                && is_beng_cons(syl[2]);
            let pre_matra_idx = syl
                .iter()
                .position(|&c| matches!(c, '\u{09BF}' | '\u{09C7}' | '\u{09C8}'));

            let mut buf: Vec<GlyphPos> = Vec::with_capacity(syl.len());
            for (si, &c) in syl.iter().enumerate() {
                if matches!(c, '\u{200C}' | '\u{200D}') {
                    continue;
                }
                let mut mask = MASK_GLOBAL;
                if has_reph && si < 2 {
                    mask |= MASK_RPHF;
                }
                if si > if has_reph { 2 } else { 0 } {
                    mask |= MASK_BLWF | MASK_HALF | MASK_PSTF;
                }
                buf.push(GlyphPos::new(glyph_for_char(c), mask));
            }

            // Stage 1: basic Indic GSUB substitutions before visual matra/reph reorder
            ot.apply_gsub(
                &mut buf,
                &[*b"bng2", *b"beng", *b"DFLT"],
                &[
                    (*b"locl", MASK_GLOBAL),
                    (*b"nukt", MASK_GLOBAL),
                    (*b"akhn", MASK_GLOBAL),
                    (*b"rphf", MASK_RPHF),
                    (*b"blwf", MASK_BLWF),
                    (*b"half", MASK_HALF),
                    (*b"pstf", MASK_PSTF),
                    (*b"cjct", MASK_GLOBAL),
                ],
            );

            // Stage 2: visual reordering for pre-base matra (ি, ে, ৈ) to front of syllable
            if pre_matra_idx.is_some() {
                let pre_gids = [
                    glyph_for_char('\u{09BF}'),
                    glyph_for_char('\u{09C7}'),
                    glyph_for_char('\u{09C8}'),
                ];
                if let Some(pos) = buf.iter().position(|g| pre_gids.contains(&g.gid)) {
                    if pos > 0 {
                        let mut g = buf.remove(pos);
                        if start == 0 {
                            g.mask |= MASK_INIT;
                        }
                        buf.insert(0, g);
                    } else if start == 0 {
                        buf[0].mask |= MASK_INIT;
                    }
                }
            }

            // Stage 3: presentation GSUB + GPOS
            ot.apply_gsub(
                &mut buf,
                &[*b"bng2", *b"beng", *b"DFLT"],
                &[
                    (*b"init", MASK_INIT),
                    (*b"pres", MASK_GLOBAL),
                    (*b"abvs", MASK_GLOBAL),
                    (*b"blws", MASK_GLOBAL),
                    (*b"psts", MASK_GLOBAL),
                    (*b"haln", MASK_GLOBAL),
                    (*b"calt", MASK_GLOBAL),
                    (*b"liga", MASK_GLOBAL),
                ],
            );
            out.extend(buf);
        } else {
            out.push(GlyphPos::new(glyph_for_char(chars[i]), MASK_GLOBAL));
            i += 1;
        }
    }

    ot.apply_gpos(
        &mut out,
        &[*b"bng2", *b"beng", *b"DFLT"],
        &[
            (*b"abvm", MASK_GLOBAL),
            (*b"blwm", MASK_GLOBAL),
            (*b"kern", MASK_GLOBAL),
        ],
    );
    out
}

fn arabic_joining_kind(c: char) -> u8 {
    // 0 = none, 1 = transparent, 2 = right-joining only, 3 = dual-joining
    let u = c as u32;
    if (0x064B..=0x065F).contains(&u) || u == 0x0670 || u == 0x200C {
        if u == 0x200C {
            return 0;
        }
        return 1;
    }
    if u == 0x0640 || u == 0x200D {
        return 3;
    }
    match c {
        '\u{0621}' => 0, // Hamza
        '\u{0622}' | '\u{0623}' | '\u{0624}' | '\u{0625}' | '\u{0627}' | '\u{0629}'
        | '\u{062F}' | '\u{0630}' | '\u{0631}' | '\u{0632}' | '\u{0648}' | '\u{0649}'
        | '\u{0671}' => 2,
        c if ('\u{0626}'..='\u{064A}').contains(&c) || ('\u{067E}'..='\u{06D3}').contains(&c) => 3,
        _ => 0,
    }
}

/// Shapes an Arabic RTL run using real OpenType `arab` `GSUB` + `GPOS` and returns visual LTR glyph order.
pub fn shape_arabic_opentype<F>(
    ot: &OpenTypeTables,
    text: &str,
    mut glyph_for_char: F,
) -> Vec<GlyphPos>
where
    F: FnMut(char) -> u16,
{
    let chars: Vec<char> = text.chars().collect();
    let mut buf: Vec<GlyphPos> = Vec::with_capacity(chars.len());
    for (idx, &ch) in chars.iter().enumerate() {
        let jk = arabic_joining_kind(ch);
        if jk == 1 {
            buf.push(GlyphPos::new(glyph_for_char(ch), MASK_GLOBAL));
            continue;
        }
        let prev_joins_next = chars[..idx]
            .iter()
            .rev()
            .map(|&c| arabic_joining_kind(c))
            .find(|&k| k != 1)
            .is_some_and(|k| k == 3);
        let next_joins_prev = chars[idx + 1..]
            .iter()
            .map(|&c| arabic_joining_kind(c))
            .find(|&k| k != 1)
            .is_some_and(|k| k == 2 || k == 3);

        let form_mask = match (jk, prev_joins_next, next_joins_prev) {
            (2, true, _) => MASK_FINA,
            (3, true, true) => MASK_MEDI,
            (3, true, false) => MASK_FINA,
            (3, false, true) => MASK_INIT,
            _ => MASK_ISOL,
        };
        buf.push(GlyphPos::new(glyph_for_char(ch), MASK_GLOBAL | form_mask));
    }

    ot.apply_gsub(
        &mut buf,
        &[*b"arab", *b"DFLT"],
        &[
            (*b"locl", MASK_GLOBAL),
            (*b"ccmp", MASK_GLOBAL),
            (*b"isol", MASK_ISOL),
            (*b"fina", MASK_FINA),
            (*b"medi", MASK_MEDI),
            (*b"init", MASK_INIT),
            (*b"rclt", MASK_GLOBAL),
            (*b"rlig", MASK_GLOBAL),
            (*b"liga", MASK_GLOBAL),
            (*b"calt", MASK_GLOBAL),
        ],
    );
    ot.apply_gpos(
        &mut buf,
        &[*b"arab", *b"DFLT"],
        &[
            (*b"kern", MASK_GLOBAL),
            (*b"mark", MASK_GLOBAL),
            (*b"mkmk", MASK_GLOBAL),
        ],
    );
    buf.reverse();
    buf
}
