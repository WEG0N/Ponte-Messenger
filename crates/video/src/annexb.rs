//! H.264 em Annex-B: separar as unidades NAL (`00 00 01` / `00 00 00 01`), saber o tipo de cada uma e garantir SPS/PPS
//! antes de cada quadro-chave (o decodificador do outro lado só começa num ponto seguro).

/// Unidades NAL de uma unidade de acesso (sem os códigos de início).
pub fn nals(au: &[u8]) -> Vec<&[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= au.len() {
        if au[i] == 0 && au[i + 1] == 0 && au[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = vec![];
    for (k, &s) in starts.iter().enumerate() {
        let mut e = starts.get(k + 1).map_or(au.len(), |&n| n - 3);
        // `00 00 00 01`: o zero extra pertence ao próximo código de início.
        while e > s && au[e - 1] == 0 {
            e -= 1;
        }
        if e > s {
            out.push(&au[s..e]);
        }
    }
    out
}

/// Tipo da unidade NAL (5 = IDR, 7 = SPS, 8 = PPS, 1 = quadro comum, 9 = delimitador).
pub fn nal_type(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |b| b & 0x1f)
}

/// A unidade tem um quadro IDR.
pub fn is_keyframe(au: &[u8]) -> bool {
    nals(au).iter().any(|n| nal_type(n) == 5)
}

/// Guarda o último SPS/PPS visto e os põe na frente de um IDR que vier sem eles.
#[derive(Default)]
pub struct ParamSets {
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
}

impl ParamSets {
    pub fn fix(&mut self, au: Vec<u8>) -> Vec<u8> {
        let ns = nals(&au);
        let (mut has_sps, mut has_pps, mut idr) = (false, false, false);
        for n in &ns {
            match nal_type(n) {
                7 => {
                    has_sps = true;
                    self.sps = Some(n.to_vec());
                }
                8 => {
                    has_pps = true;
                    self.pps = Some(n.to_vec());
                }
                5 => idr = true,
                _ => {}
            }
        }
        if !idr || (has_sps && has_pps) {
            return au;
        }
        let (Some(sps), Some(pps)) = (&self.sps, &self.pps) else {
            return au;
        };
        let mut out = Vec::with_capacity(au.len() + sps.len() + pps.len() + 8);
        for p in [sps, pps] {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(p);
        }
        out.extend_from_slice(&au);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_and_prepends_parameter_sets() {
        let first = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 9, 9,
        ]
        .to_vec();
        let ns = nals(&first);
        assert_eq!(
            ns.iter().map(|n| nal_type(n)).collect::<Vec<_>>(),
            [7, 8, 5]
        );
        assert!(is_keyframe(&first));
        let mut ps = ParamSets::default();
        assert_eq!(ps.fix(first.clone()), first, "já tem SPS/PPS");
        let p_frame = [0, 0, 0, 1, 0x41, 7].to_vec();
        assert_eq!(ps.fix(p_frame.clone()), p_frame);
        let bare_idr = [0, 0, 0, 1, 0x65, 5].to_vec();
        let fixed = ps.fix(bare_idr);
        assert_eq!(
            nals(&fixed).iter().map(|n| nal_type(n)).collect::<Vec<_>>(),
            [7, 8, 5]
        );
    }
}

#[cfg(test)]
mod fuzz {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4000))]

        /// Dados quaisquer vindos da rede: separar, classificar e reparar nunca entram em pânico, e o reparo só
        /// acrescenta (nunca perde bytes).
        #[test]
        fn annexb_never_panics(chunks in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..64), 0..8)) {
            let mut au = vec![];
            for (i, c) in chunks.iter().enumerate() {
                if i % 2 == 0 { au.extend_from_slice(&[0, 0, 0, 1]); } else { au.extend_from_slice(&[0, 0, 1]); }
                au.extend_from_slice(c);
            }
            for n in nals(&au) {
                let _ = nal_type(n);
            }
            let _ = is_keyframe(&au);
            let mut ps = ParamSets::default();
            let fixed = ps.fix(au.clone());
            prop_assert!(fixed.len() >= au.len());
            let _ = nals(&[]);
            let _ = is_keyframe(&[0, 0, 1]);
        }
    }
}
