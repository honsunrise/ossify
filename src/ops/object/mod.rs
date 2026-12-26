pub mod acl;
pub mod base;
pub mod folder;
pub mod legal_hold;
pub mod multipart_upload;
pub mod retention;
pub mod select;
pub mod symbolic_link;
pub mod tagging;

pub(crate) fn validate_optional_version_id(version_id: Option<&str>) -> crate::Result<()> {
    if version_id == Some("") {
        return Err(crate::Error::InvalidArgument(
            "version_id must not be empty; omit it to target the latest version".into(),
        ));
    }
    Ok(())
}
