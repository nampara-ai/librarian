//! The active workspace, what has been verified for it, and the transaction
//! that activates a changed configuration.
use crate::{
    config::{Config, default_library},
    credentials::{self, Vault},
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Location {
    pub root: PathBuf,
    pub config: PathBuf,
}
impl Location {
    pub fn for_root(root: PathBuf) -> Self {
        Self {
            config: root.join("config.toml"),
            root,
        }
    }
    pub fn active() -> Result<Self> {
        let path = default_library().join("active-profile.json");
        if !path.exists() {
            return Ok(Self::for_root(default_library()));
        }
        serde_json::from_slice(&std::fs::read(path)?).context("Cannot read active runtime profile")
    }
    pub fn activate(&self) -> Result<()> {
        write_json(&default_library().join("active-profile.json"), self)
    }
    /// A workspace is established once its configuration file exists. Nothing
    /// else is needed to open Home and to parse.
    pub fn established(&self) -> bool {
        self.config.is_file()
    }
}
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    crate::studio::check_output_folder(parent)?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    file.flush()?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// The fingerprint written by releases that kept one stamp for everything.
/// Read only to carry an earlier verification forward.
fn legacy_key(config: &Config) -> Result<String> {
    let p = &config.provider;
    Ok(blake3::hash(&serde_json::to_vec(&serde_json::json!({"kind":p.kind,"endpoint":p.base_url,"credential":p.credential,"model":p.model,"vision_model":p.vision_model,"format":p.structured_output,"ocr":config.processing.ocr,"ocr_language":config.processing.ocr_language}))?).to_hex().to_string())
}

/// Identifies what a connection check establishes: this protocol, at this
/// endpoint, with this key, reaches this model and gets a structured reply.
/// Output preferences, processing defaults, ceilings and prices are not part
/// of it, so changing them does not call for another billed request. A newly
/// entered key always has a new account name and therefore a new fingerprint.
pub fn provider_fingerprint(config: &Config) -> String {
    let p = &config.provider;
    let value = serde_json::json!({
        "check": "provider-v1",
        "kind": p.kind,
        "endpoint": p.base_url.trim_end_matches('/'),
        "account": p.credential.as_ref().map(|c| c.account.as_str()),
        "key_env": if p.credential.is_none() { Some(p.key_env.as_str()) } else { None },
        "model": p.model,
        "vision_model": p.vision_model,
        "structured_output": p.structured_output,
    });
    blake3::hash(value.to_string().as_bytes())
        .to_hex()
        .to_string()
}

/// One successful connection check.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProviderCheck {
    pub fingerprint: String,
    pub verified_at: i64,
    pub model: String,
    #[serde(default)]
    pub input_tokens: i64,
    #[serde(default)]
    pub output_tokens: i64,
    #[serde(default)]
    pub estimated_cost: Option<f64>,
    /// The check sent an image. A check without one covers only the fast
    /// pipeline with image reading off. Records written before this field
    /// existed were all image checks.
    #[serde(default = "image_check")]
    pub image: bool,
    #[serde(default)]
    pub text_model_checked: bool,
}
fn separate_models(config: &Config) -> bool {
    !config.provider.vision_model.is_empty()
        && config.provider.vision_model != config.provider.model
}

pub fn check_requests(config: &Config) -> u8 {
    if !text_only(config) && separate_models(config) {
        2
    } else {
        1
    }
}

impl ProviderCheck {
    pub fn covers(&self, config: &Config) -> bool {
        self.fingerprint == provider_fingerprint(config)
            && (self.image || text_only(config))
            && (!self.image || !separate_models(config) || self.text_model_checked)
    }
}

fn image_check() -> bool {
    true
}

/// Whether the configuration can be verified without an image: the fast
/// pipeline sends text only when image reading is off.
pub fn text_only(config: &Config) -> bool {
    config.processing.pipeline == "fast" && !config.processing.vision
}

/// What has been verified for a workspace: provider access. Whether the local
/// engines are installed is read from the engine files each time it is shown,
/// and nothing here says anything about the quality of a processed document.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Verification {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub provider: Option<ProviderCheck>,
}

impl Verification {
    fn path(root: &Path) -> PathBuf {
        root.join("verification.json")
    }
    pub fn load(location: &Location, config: &Config) -> Self {
        if let Ok(bytes) = std::fs::read(Self::path(&location.root)) {
            return serde_json::from_slice(&bytes).unwrap_or_default();
        }
        // A workspace set up by an earlier release carries one stamp. It is
        // honoured while the configuration it covered is unchanged.
        let Ok(bytes) = std::fs::read(location.root.join("setup-complete.json")) else {
            return Self::default();
        };
        let Ok(stamp) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return Self::default();
        };
        let unchanged = legacy_key(config)
            .ok()
            .is_some_and(|key| stamp["configuration"].as_str() == Some(key.as_str()));
        if !unchanged {
            return Self::default();
        }
        let at = stamp["verified_at"].as_i64().unwrap_or(0);
        Self {
            version: 2,
            provider: Some(ProviderCheck {
                fingerprint: provider_fingerprint(config),
                verified_at: at,
                model: config.provider.model.clone(),
                input_tokens: 0,
                output_tokens: 0,
                estimated_cost: None,
                image: true,
                text_model_checked: false,
            }),
        }
    }
    /// Write the record of a workspace that has only the stamp of an earlier
    /// release, so that later changes are judged by the present fingerprint.
    pub fn carry_forward(location: &Location, config: &Config) {
        if !Self::path(&location.root).exists() && location.root.is_dir() {
            let record = Self::load(location, config);
            if record.provider.is_some() {
                let _ = record.save(&location.root);
            }
        }
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        write_json(
            &Self::path(root),
            &Self {
                version: 2,
                ..self.clone()
            },
        )
    }
    /// The recorded check, if it covers this configuration.
    pub fn provider_for(&self, config: &Config) -> Option<&ProviderCheck> {
        self.provider.as_ref().filter(|check| check.covers(config))
    }
}

/// Whether work that calls a model can start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ai {
    /// Editing, classification and visual reading are all off.
    NotNeeded,
    /// No provider, key or model has been chosen.
    NotConnected,
    /// The key was kept for one session and is not in this process.
    KeyMissing,
    /// A provider is configured but this combination has not passed a check.
    Unverified,
    Ready,
}

pub fn ai_state(location: &Location, config: &Config) -> Ai {
    let p = &config.processing;
    if !(p.edit || p.classify || p.vision) {
        return Ai::NotNeeded;
    }
    let provider = &config.provider;
    if provider.model.is_empty() {
        return Ai::NotConnected;
    }
    match &provider.credential {
        Some(reference) if reference.session_only => {
            if credentials::resolve(provider).is_err() {
                return Ai::KeyMissing;
            }
        }
        Some(_) => {}
        None => {
            let from_environment = !provider.key_env.is_empty()
                && std::env::var_os(&provider.key_env).is_some_and(|v| !v.is_empty());
            if !from_environment && !crate::catalog::local(config) {
                return Ai::NotConnected;
            }
        }
    }
    if Verification::load(location, config)
        .provider_for(config)
        .is_some()
    {
        Ai::Ready
    } else {
        Ai::Unverified
    }
}

/// The configuration, and the key if one was stored, are in force, but a
/// record that follows them could not be written.
#[derive(Debug)]
pub struct SavedIncomplete(pub String);
impl std::fmt::Display for SavedIncomplete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SavedIncomplete {}

#[derive(Serialize, Deserialize)]
struct Journal {
    #[serde(default)]
    before: Option<Before>,
    account: String,
    endpoint: String,
}

fn journal(root: &Path) -> PathBuf {
    root.join("pending-credential.json")
}

pub fn settings_lock(location: &Location) -> Result<std::fs::File> {
    use fs2::FileExt;
    crate::studio::check_output_folder(&location.root)?;
    std::fs::create_dir_all(&location.root)?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(location.root.join("setup.lock"))?;
    file.try_lock_exclusive()
        .context("Setup is saving in another window. Try again shortly.")?;
    Ok(file)
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Before {
    config: PathBuf,
    digest: Option<String>,
}

impl Before {
    fn read(location: &Location) -> Result<Self> {
        let config = std::path::absolute(&location.config)?;
        let digest = match config.symlink_metadata() {
            Ok(_) => Some(crate::export::file_digest(&config)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok(Self { config, digest })
    }
}

pub fn recover(vault: &dyn Vault, location: &Location) -> Result<bool> {
    if !journal(&location.root).try_exists()? {
        return Ok(false);
    }
    let _lock = settings_lock(location)?;
    recover_pending(vault, location)
}

fn recover_pending(vault: &dyn Vault, location: &Location) -> Result<bool> {
    let path = journal(&location.root);
    let bytes = match std::fs::read(&path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let pending: Journal = serde_json::from_slice(&bytes)
        .context("The interrupted key record cannot be read. No key was removed.")?;
    let observed = Before::read(location)?;
    let config = Config::load(&location.config)
        .context("Cannot verify the saved settings. The key and recovery record are unchanged.")?;
    let referenced = config
        .provider
        .credential
        .is_some_and(|c| c.account == pending.account && !c.session_only);
    if !referenced {
        anyhow::ensure!(
            pending.before.as_ref() == Some(&observed) && Before::read(location)? == observed,
            "The settings changed during an interrupted setup. The previous key has been kept. Restore the settings from that setup before trying again."
        );
        credentials::CredentialRef {
            account: pending.account.clone(),
            endpoint: pending.endpoint.clone(),
            session_only: false,
        }
        .check_endpoint(&pending.endpoint)?;
        vault.available()?;
        vault.delete(&pending.account)?;
    }
    std::fs::remove_file(&path)?;
    Ok(!referenced)
}

/// Make a prepared configuration the active one, as one transaction.
///
/// Until this is called nothing outside the memory of the process has changed:
/// a newly entered key is held under a session reference. Here the key is
/// stored if the owner chose to remember it, the configuration is written,
/// and the verification record is written. The caller then records the
/// workspace as the active one with `Location::activate`.
///
/// If the configuration cannot be written, a key stored a moment earlier is
/// removed again and the previous configuration stays in force. If the process
/// stops between storing the key and writing the configuration, the journal
/// lets `recover` remove the key at the next start. Keys that existed before
/// are never touched: every entered key has a new account name.
///
/// Once the configuration is written the key and the configuration are in
/// force. A failure after that point is returned as `SavedIncomplete`, so
/// that the caller does not report that nothing changed.
pub fn activate(
    vault: &dyn Vault,
    location: &Location,
    config: &Config,
    remember: bool,
    verification: &Verification,
) -> Result<Config> {
    let _lock = settings_lock(location)?;
    activate_locked(vault, location, config, remember, verification)
}

fn activate_locked(
    vault: &dyn Vault,
    location: &Location,
    config: &Config,
    remember: bool,
    verification: &Verification,
) -> Result<Config> {
    recover_pending(vault, location)?;
    let mut config = config.clone();
    config.validate()?;
    std::fs::create_dir_all(&location.root)?;
    let mut stored: Option<String> = None;
    if remember
        && let Some(reference) = config.provider.credential.clone()
        && reference.session_only
    {
        // Asked before anything is written, so that a store that is absent
        // leaves no journal behind.
        vault.available()?;
        write_json(
            &journal(&location.root),
            &Journal {
                before: Some(Before::read(location)?),
                account: reference.account.clone(),
                endpoint: reference.endpoint.clone(),
            },
        )?;
        match credentials::persist(vault, &reference) {
            Ok(persistent) => {
                stored = Some(persistent.account.clone());
                config.provider.credential = Some(persistent);
            }
            Err(error) => {
                // The write may have happened before the read-back failed.
                if vault.delete(&reference.account).is_ok() {
                    let _ = std::fs::remove_file(journal(&location.root));
                }
                return Err(error);
            }
        }
    }
    if let Err(error) = config.save(&location.config) {
        if let Some(account) = &stored
            && vault.delete(account).is_ok()
        {
            let _ = std::fs::remove_file(journal(&location.root));
        }
        return Err(error).context("The configuration could not be written; nothing was changed");
    }
    // The configuration now refers to the key: the transaction is committed.
    let _ = std::fs::remove_file(journal(&location.root));
    verification.save(&location.root).map_err(|error| {
        anyhow::Error::new(SavedIncomplete(format!(
            "the verification record could not be written: {error:#}"
        )))
    })?;
    Ok(config)
}

#[derive(Default)]
pub struct PendingKey {
    account: Option<String>,
    previous: Option<credentials::CredentialRef>,
}

impl PendingKey {
    pub fn stage(&mut self, config: &mut Config, secret: &str) -> Result<()> {
        let key = credentials::hold(&config.provider.base_url, secret)?;
        *self = Self {
            account: Some(key.account.clone()),
            previous: None,
        };
        config.provider.namespace.clone_from(&key.account);
        config.provider.credential = Some(key);
        Ok(())
    }

    pub fn held(&self, config: &Config) -> bool {
        config
            .provider
            .credential
            .as_ref()
            .is_some_and(|r| r.session_only && self.account.as_ref() == Some(&r.account))
    }

    pub fn reconnect(
        &mut self,
        config: &Config,
        previous: Option<credentials::CredentialRef>,
    ) -> Result<()> {
        if let Some(old) = &previous {
            old.check_endpoint(&config.provider.base_url)?;
            anyhow::ensure!(
                old.session_only && self.held(config),
                "Enter a new key for this session first."
            );
        }
        self.previous = previous;
        Ok(())
    }

    pub fn reconnecting(&self) -> bool {
        self.previous.is_some()
    }

    pub fn save(
        &mut self,
        location: &Location,
        config: &Config,
        store: bool,
        record: &Verification,
    ) -> Result<Config> {
        self.save_checked(location, config, store, record, || Ok(()))
    }

    pub fn save_checked(
        &mut self,
        location: &Location,
        config: &Config,
        store: bool,
        record: &Verification,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<Config> {
        let _lock = settings_lock(location)?;
        check()?;
        let fresh = self.held(config);
        anyhow::ensure!(!store || fresh, "Enter a new key to store it.");
        if fresh {
            anyhow::ensure!(
                !config.provider.model.is_empty() && record.provider_for(config).is_some(),
                "Check the new key with a model before saving it."
            );
        }
        let Some(old) = self.previous.as_ref().filter(|_| fresh) else {
            let result =
                activate_locked(&credentials::SystemVault, location, config, store, record);
            if fresh
                && !store
                && (result.is_ok() || result.as_ref().is_err_and(|e| e.is::<SavedIncomplete>()))
            {
                self.account = None;
            }
            return result;
        };
        anyhow::ensure!(
            !store,
            "An existing session reference cannot be saved to the credential store."
        );
        old.check_endpoint(&config.provider.base_url)?;
        let current = Config::load(&location.config)?;
        anyhow::ensure!(
            current
                .provider
                .credential
                .as_ref()
                .is_some_and(|k| k.session_only
                    && k.account == old.account
                    && k.endpoint == old.endpoint),
            "The previous session reference has changed. Reopen setup."
        );
        let value =
            credentials::resolve(&config.provider)?.context("Enter the session key again")?;
        let mut updated = config.clone();
        updated.provider.credential = Some(old.clone());
        updated.provider.namespace.clone_from(&old.account);
        let mut verified = record.clone();
        verified
            .provider
            .as_mut()
            .context("Check the new key first")?
            .fingerprint = provider_fingerprint(&updated);
        let result = activate_locked(
            &credentials::SystemVault,
            location,
            &updated,
            false,
            &verified,
        );
        if result.is_ok() || result.as_ref().is_err_and(|e| e.is::<SavedIncomplete>()) {
            credentials::reconnect_session(old, &updated.provider.base_url, &value).map_err(
                |_| SavedIncomplete("Reopen setup to reconnect the session key.".to_owned()),
            )?;
        }
        result
    }
}

impl Drop for PendingKey {
    fn drop(&mut self) {
        if let Some(account) = &self.account {
            credentials::release_staged(account);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Mutex};
    use zeroize::Zeroizing;

    #[derive(Default)]
    struct Table(Mutex<HashMap<String, String>>);
    impl Vault for Table {
        fn available(&self) -> Result<()> {
            Ok(())
        }
        fn set(&self, account: &str, secret: &str) -> Result<()> {
            self.0.lock().unwrap().insert(account.into(), secret.into());
            Ok(())
        }
        fn get(&self, account: &str) -> Result<Zeroizing<String>> {
            self.0
                .lock()
                .unwrap()
                .get(account)
                .cloned()
                .map(Zeroizing::new)
                .context("no entry")
        }
        fn delete(&self, account: &str) -> Result<()> {
            self.0.lock().unwrap().remove(account);
            Ok(())
        }
    }
    impl Table {
        fn accounts(&self) -> Vec<String> {
            let mut names: Vec<String> = self.0.lock().unwrap().keys().cloned().collect();
            names.sort();
            names
        }
    }

    fn with_key(base: &Config, secret: &str) -> Config {
        let mut config = base.clone();
        config.provider.credential =
            Some(credentials::hold(&config.provider.base_url, secret).unwrap());
        config
    }

    /// Activation either takes effect whole or leaves no trace: an entered key
    /// reaches the store only with a configuration that refers to it, and an
    /// interruption or a failed write leaves the earlier configuration and
    /// its key in force with nothing new left behind.
    #[test]
    fn activation_is_all_or_nothing_and_recovers_from_interruption() {
        let temp = tempfile::tempdir().unwrap();
        let location = Location::for_root(temp.path().join("workspace"));
        let vault = Table::default();
        let mut base = Config::default();
        base.provider.model = "model-a".into();

        // 1. A first activation stores the key and refers to it.
        let first = with_key(&base, "key-one");
        let active = activate(&vault, &location, &first, true, &Verification::default()).unwrap();
        let first_account = active.provider.credential.clone().unwrap().account;
        assert!(!active.provider.credential.as_ref().unwrap().session_only);
        assert_eq!(vault.accounts(), vec![first_account.clone()]);
        assert!(!journal(&location.root).exists());
        assert_eq!(
            Config::load(&location.config)
                .unwrap()
                .provider
                .credential
                .unwrap()
                .account,
            first_account
        );

        // 2. Setup is abandoned after a new key was entered: nothing is stored.
        let _abandoned = with_key(&active, "key-two");
        assert_eq!(vault.accounts(), vec![first_account.clone()]);

        // 3. The process stops after the key was stored and before the
        //    configuration was written. The next start removes that key and
        //    keeps the active configuration and its key.
        let interrupted = with_key(&active, "key-three");
        let pending = interrupted.provider.credential.clone().unwrap();
        write_json(
            &journal(&location.root),
            &Journal {
                before: Some(Before::read(&location).unwrap()),
                account: pending.account.clone(),
                endpoint: pending.endpoint.clone(),
            },
        )
        .unwrap();
        credentials::persist(&vault, &pending).unwrap();
        assert_eq!(vault.accounts().len(), 2);
        let locked = settings_lock(&location).unwrap();
        assert!(recover(&vault, &location).is_err());
        assert_eq!(vault.accounts().len(), 2);
        drop(locked);
        assert!(recover(&vault, &location).unwrap());
        assert_eq!(vault.accounts(), vec![first_account.clone()]);
        assert!(!journal(&location.root).exists());
        assert!(!recover(&vault, &location).unwrap(), "recovery runs once");

        // 4. The configuration cannot be written: the new key is removed again
        //    and the earlier configuration is untouched.
        std::fs::write(temp.path().join("not-a-folder"), b"").unwrap();
        let blocked = Location {
            root: location.root.clone(),
            config: temp.path().join("not-a-folder").join("config.toml"),
        };
        let attempt = with_key(&active, "key-four");
        assert!(activate(&vault, &blocked, &attempt, true, &Verification::default()).is_err());
        assert_eq!(vault.accounts(), vec![first_account.clone()]);
        assert!(!journal(&location.root).exists());
        assert_eq!(
            Config::load(&location.config)
                .unwrap()
                .provider
                .credential
                .unwrap()
                .account,
            first_account
        );

        // 5. The same attempt, retried where it can succeed, stores one key.
        //    The earlier key stays: jobs queued under it still need it.
        let retried =
            activate(&vault, &location, &attempt, true, &Verification::default()).unwrap();
        let second_account = retried.provider.credential.unwrap().account;
        let mut expected = vec![first_account.clone(), second_account.clone()];
        expected.sort();
        assert_eq!(vault.accounts(), expected);

        // 6. A journal left by an activation that did complete is only cleared.
        write_json(
            &journal(&location.root),
            &Journal {
                before: None,
                account: second_account,
                endpoint: base.provider.base_url.clone(),
            },
        )
        .unwrap();
        let saved = std::fs::read(&location.config).unwrap();
        std::fs::write(&location.config, b"provider = [").unwrap();
        let recovery = recover(&vault, &location);
        assert_eq!(vault.accounts(), expected);
        assert!(journal(&location.root).is_file());
        assert!(recovery.is_err());
        std::fs::write(&location.config, saved).unwrap();
        assert!(!recover(&vault, &location).unwrap());
        assert_eq!(vault.accounts().len(), 2);

        // 7. A key kept for the session never reaches the store.
        let session = with_key(&base, "key-five");
        let kept = activate(&vault, &location, &session, false, &Verification::default()).unwrap();
        assert!(kept.provider.credential.unwrap().session_only);
        assert_eq!(vault.accounts().len(), 2);
    }

    #[test]
    fn cancelled_reconnection_does_not_change_a_queued_jobs_key() {
        let temp = tempfile::tempdir().unwrap();
        let location = Location::for_root(temp.path().join("workspace"));
        let mut baseline = with_key(&Config::default(), "initial-key");
        baseline.provider.model = "model-a".into();
        baseline.save(&location.config).unwrap();
        let staged = {
            let mut config = baseline.clone();
            let mut draft = PendingKey::default();
            draft.stage(&mut config, "replacement").unwrap();
            draft
                .reconnect(&config, baseline.provider.credential.clone())
                .unwrap();
            assert_eq!(
                credentials::resolve(&config.provider)
                    .unwrap()
                    .unwrap()
                    .as_str(),
                "replacement"
            );
            assert!(
                draft
                    .save(&location, &config, false, &Verification::default())
                    .is_err()
            );
            config
        };
        assert!(credentials::resolve(&staged.provider).is_err());
        let saved = Config::load(&location.config).unwrap();
        for provider in [baseline.provider, saved.provider] {
            assert_eq!(
                credentials::resolve(&provider).unwrap().unwrap().as_str(),
                "initial-key"
            );
        }
    }

    /// A check is reused exactly as long as what it established is unchanged.
    #[test]
    fn a_connection_check_covers_only_what_it_established() {
        let mut config = Config::default();
        config.provider.model = "model-a".into();
        config.provider.credential =
            Some(credentials::hold(&config.provider.base_url, "key").unwrap());
        let verified = Verification {
            version: 2,
            provider: Some(ProviderCheck {
                fingerprint: provider_fingerprint(&config),
                verified_at: 1,
                model: config.provider.model.clone(),
                input_tokens: 0,
                output_tokens: 0,
                estimated_cost: None,
                image: true,
                text_model_checked: false,
            }),
        };

        // Settings that do not bear on access keep the check.
        let mut unrelated = config.clone();
        unrelated.output.title = false;
        unrelated.output.filename = "{title}.md".into();
        unrelated.processing.max_requests = 7;
        unrelated.processing.max_generated_tokens = 9000;
        unrelated.processing.house_style = "British spelling".into();
        unrelated.processing.ocr = "off".into();
        unrelated.processing.page_concurrency = 1;
        unrelated.provider.concurrency = 1;
        unrelated.provider.timeout_seconds = 30;
        unrelated.provider.input_price_per_million = Some(1.0);
        assert!(verified.provider_for(&unrelated).is_some());
        // Storing the same key persistently keeps its account name.
        let mut stored = config.clone();
        stored.provider.credential.as_mut().unwrap().session_only = false;
        assert!(verified.provider_for(&stored).is_some());

        // Each of these changes what was established.
        let changes: [fn(&mut Config); 6] = [
            |c| c.provider.model = "model-b".into(),
            |c| c.provider.vision_model = "model-v".into(),
            |c| c.provider.kind = "chat".into(),
            |c| c.provider.structured_output = "json".into(),
            |c| {
                c.provider.base_url = "https://example.invalid/v1".into();
                c.provider.credential.as_mut().unwrap().endpoint =
                    "https://example.invalid/v1".into();
            },
            |c| {
                c.provider.credential =
                    Some(credentials::hold(&c.provider.base_url, "another-key").unwrap())
            },
        ];
        for change in changes {
            let mut changed = config.clone();
            change(&mut changed);
            assert!(verified.provider_for(&changed).is_none());
        }
    }
}
