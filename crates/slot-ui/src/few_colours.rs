//! Fewer colours for a picture: the ones it has are split in groups at their widest channel, and each
//! group takes its middle one.

use crate::pixel_sheet::Ink;

/// Leaves `px` with `most` colours at the most.
pub(crate) fn few_colours<At>(px: &mut [(At, Ink)], most: usize) {
    let mut groups: Vec<&mut [(At, Ink)]> = vec![px];
    while groups.len() < most {
        let wide = |g: &[(At, Ink)]| (0..3).map(|c| (spread(g, c), c)).max().unwrap_or((0, 0));
        // The group with the most to lose: many pixels, far apart.
        let Some((at, channel)) = (0..groups.len())
            .map(|i| (wide(groups[i]), i))
            .filter(|((apart, _), _)| *apart > 0)
            .max_by_key(|((apart, _), i)| *apart * groups[*i].len())
            .map(|((_, channel), i)| (i, channel))
        else {
            break;
        };
        let group = groups.swap_remove(at);
        group.sort_by_key(|(_, ink)| ink[channel]);
        let (low, high) = group.split_at_mut(group.len() / 2);
        groups.extend([low, high]);
    }
    for group in groups.into_iter().filter(|g| !g.is_empty()) {
        let mean = [0, 1, 2].map(|c| (group.iter().map(|(_, ink)| u32::from(ink[c])).sum::<u32>() / group.len() as u32) as u8);
        group.iter_mut().for_each(|(_, ink)| *ink = mean);
    }
}

fn spread<At>(group: &[(At, Ink)], channel: usize) -> usize {
    let values = || group.iter().map(|(_, ink)| ink[channel]);
    usize::from(values().max().unwrap_or(0) - values().min().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colours_left_are_near_those_that_were_there() {
        let mut few = vec![((), [10, 0, 0]), ((), [12, 0, 0]), ((), [0, 200, 0]), ((), [0, 204, 0])];
        few_colours(&mut few, 2);
        assert_eq!(few.iter().map(|p| p.1).collect::<std::collections::BTreeSet<_>>(), [[0, 202, 0], [11, 0, 0]].into());
        few_colours(&mut few, 9);
        assert_eq!(few.len(), 4, "nothing left to split");
        few_colours::<()>(&mut [], 4);
    }
}
