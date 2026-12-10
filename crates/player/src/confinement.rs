use std::io;

use landlock::{
    AccessFs, CompatLevel, Compatible, PathBeneath, PathFd, PathFdError, Ruleset, RulesetAttr,
    RulesetCreatedAttr, RulesetStatus,
};

const WRITE_CONFINEMENT_ERROR: &str = "The player requires Linux Landlock write confinement.";

pub(crate) fn restrict_file_writes() -> io::Result<()> {
    apply_policy().map_err(|error| io::Error::other(format!("{WRITE_CONFINEMENT_ERROR} {error}")))
}

fn apply_policy() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let file_writes = AccessFs::WriteFile | AccessFs::Truncate;
    let mut policy = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(file_writes)?
        .create()?
        .add_rule(PathBeneath::new(PathFd::new("/dev/null")?, file_writes))?;

    // Flatpak populates this directory with the DRM devices it shares with the worker.
    match PathFd::new("/dev/dri") {
        Ok(devices) => policy = policy.add_rule(PathBeneath::new(devices, file_writes))?,
        Err(PathFdError::OpenCall { source, .. }) if source.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let status = policy.restrict_self()?;
    if status.ruleset != RulesetStatus::FullyEnforced || !status.no_new_privs {
        return Err("The requested write restrictions were not enforced.".into());
    }
    Ok(())
}
