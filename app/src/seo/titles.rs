//! The document's `<title>`: the home's sentence whole, any other page's
//! title followed by the site's name.

/// The home's title, whole: the same English sentence in every interface
/// language.
pub(crate) const HOME: &str = "PaliCanon Search: search the Pāli Canon by words or by meaning";

/// The document's `<title>`: [`HOME`] as it is, any other title as
/// `Anattā · PaliCanon Search`.
pub(crate) fn document(title: &str) -> String {
    if title == HOME {
        title.to_owned()
    } else {
        format!("{title} · {}", super::SITE_NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::{HOME, document};

    #[test]
    fn document_suffixes_all_but_the_home() {
        assert_eq!(document("Anattā"), "Anattā · PaliCanon Search");
        assert_eq!(
            document("Anattā"),
            format!("Anattā · {}", crate::seo::SITE_NAME)
        );
        assert_eq!(document(HOME), HOME);
    }

    #[test]
    fn the_home_title_has_no_em_dash() {
        assert!(!HOME.contains('\u{2014}'), "{HOME}");
    }
}
