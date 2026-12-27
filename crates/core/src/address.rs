//! Texts the file explorer needs: search addresses and names for new folders.

/// The address Windows shows search results under, for everything below `folder`.
pub fn search(words: &str, folder: &str) -> String {
    format!("search-ms:displayname={0}&query={0}&crumb=location:{1}", escape(words), escape(folder))
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// "New folder", or "New folder (2)" if there is one already.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    (2..).map(|i| format!("{name} ({i})")).find(|n| !taken(n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_addresses() {
        let address = search("Büro & Co", "C:\\Users\\me");
        assert!(address.ends_with("query=B%C3%BCro%20%26%20Co&crumb=location:C%3A%5CUsers%5Cme"), "{address}");
    }

    #[test]
    fn names() {
        assert_eq!(free_name("New folder", |_| false), "New folder");
        assert_eq!(free_name("New folder", |n| ["New folder", "New folder (2)"].contains(&n)), "New folder (3)");
    }
}
