//! A fixed visual identity per profile, independent of library and display order.
//! These names and the shuffle are part of the mapping. Changing either would
//! reassign existing desktops, even though no image data is saved in profiles.
const ART: [&str; 10] = [
    "Cabin", "Fjord", "Atrium", "Steps", "Columns", "Ridge", "Oculus", "Snow", "Dunes", "Tower",
];

fn shuffled(block: u32) -> [&'static str; ART.len()] {
    let mut deck = ART;
    // Fixed-width arithmetic keeps the Fisher-Yates sequence stable across builds.
    let mut state = block.wrapping_add(24).wrapping_mul(0x9e37_79b9);
    for i in (1..deck.len()).rev() {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let j = (u64::from(state) * (i as u64 + 1)) >> 32;
        deck.swap(i, j as usize);
    }
    deck
}

pub fn name(id: u64) -> &'static str {
    let ordinal = id.saturating_sub(1);
    let block = (ordinal / ART.len() as u64) as u32;
    let index = (ordinal % ART.len() as u64) as usize;
    let mut deck = shuffled(block);
    // Don't repeat the last card at the boundary between two decks.
    if index < 2 && block > 0 && deck[0] == shuffled(block - 1)[ART.len() - 1] {
        deck.swap(0, 1);
    }
    deck[index]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, path::Path};

    #[test]
    fn each_batch_uses_all_assets_without_boundary_repeats() {
        for first in (1..=1000).step_by(ART.len()) {
            let cards: HashSet<_> = (first..first + ART.len() as u64).map(name).collect();
            assert_eq!(cards.len(), ART.len());
            if first > 1 {
                assert_ne!(name(first - 1), name(first));
            }
        }
        for item in ART {
            assert!(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("resources/{item}.jpg"))
                    .is_file()
            );
        }
    }

    #[test]
    fn existing_ids_keep_their_visual_identity() {
        assert_eq!(
            (1..=10).map(name).collect::<Vec<_>>(),
            [
                "Ridge", "Oculus", "Atrium", "Snow", "Steps", "Fjord", "Tower", "Cabin", "Columns",
                "Dunes"
            ]
        );
    }
}
