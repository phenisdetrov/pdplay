//! The name that a color profile (ICC) gives itself.

pub fn name(profile: &[u8]) -> Option<String> {
    let tags = (0..number(profile, 128)?.min(100)).filter_map(|index| profile.get(132 + index * 12..)?.get(..12));
    let tag = tags.into_iter().find(|tag| tag.starts_with(b"desc"))?;
    let text = profile.get(number(tag, 4)?..)?.get(..number(tag, 8)?)?;
    let name = match text.get(..4)? {
        b"desc" => String::from_utf8_lossy(text.get(12..)?.get(..number(text, 8)?)?).into_owned(),
        // In several languages, of which the first one is taken.
        b"mluc" => String::from_utf16be_lossy(text.get(number(text, 24)?..)?.get(..number(text, 20)?)?),
        _ => return None,
    };
    let name = name.trim_end_matches('\0').trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn number(bytes: &[u8], at: usize) -> Option<usize> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes) as usize)
}
