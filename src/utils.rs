use percent_encoding::{PercentEncode, utf8_percent_encode};

use crate::ser::URI_COMPONENT;

pub(crate) fn encoded_path(path: &str) -> PercentEncode<'_> {
    const PATH: &percent_encoding::AsciiSet = &URI_COMPONENT.remove(b'/');
    utf8_percent_encode(path, PATH)
}

#[inline]
pub fn escape_path(url_path: &str) -> String {
    encoded_path(url_path).to_string()
}
