//! The scripted instance as a process, for a product that runs outside the
//! test process.
//!
//! It prints one JSON line naming the origin it names itself by, the
//! address it listens on and the personal access token, then serves until
//! interrupted. `--phone-script` loads every phone fixture from one file
//! (the crate README documents it); `--public-origin` names the origin a
//! client outside the host reaches it by; `--harness-release` serves a file
//! as the release on the harness feed.

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use serde::Serialize;
use systemprompt_models::bridge::manifest::HostExtensionId;
use systemprompt_scripted_instance::{
    HarnessRelease, ManifestFault, ManifestFixture, ModelFixture, ModelScript, PhoneScript,
    PluginFixture, ScriptedInstance, TestPat, VerdictScript,
};

/// The line printed once the instance serves.
#[derive(Debug, Serialize)]
struct Ready<'a> {
    base_url: &'a str,
    local_url: String,
    pat: &'a str,
}

#[derive(Debug, Clone)]
struct SeededDocument {
    path: String,
    file: PathBuf,
}

fn seeded_document(value: &str) -> Result<SeededDocument, String> {
    match value.split_once('=') {
        Some((path, file)) if !path.is_empty() && !file.is_empty() => Ok(SeededDocument {
            path: path.to_owned(),
            file: PathBuf::from(file),
        }),
        _ => Err("expected <PATH>=<FILE>: the Drive path, then the local file".to_owned()),
    }
}

#[derive(Debug, Clone)]
struct SeededRelease {
    version: String,
    file: PathBuf,
}

fn seeded_release(value: &str) -> Result<SeededRelease, String> {
    match value.split_once('=') {
        Some((version, file)) if !version.is_empty() && !file.is_empty() => Ok(SeededRelease {
            version: version.to_owned(),
            file: PathBuf::from(file),
        }),
        _ => Err("expected <VERSION>=<FILE>: the release version, then the artifact".to_owned()),
    }
}

fn host_extension(value: &str) -> Result<HostExtensionId, String> {
    HostExtensionId::try_new(value).map_err(|error| error.to_string())
}

#[derive(Debug, Parser)]
#[command(
    name = "systemprompt-scripted-instance",
    about = "A scripted stand-in for a systemprompt instance and its model"
)]
struct Cli {
    #[arg(long, default_value_t = 0)]
    port: u16,

    #[arg(
        long,
        value_name = "ADDR",
        default_value_t = IpAddr::V4(Ipv4Addr::LOCALHOST),
        help = "The address to listen on, loopback by default"
    )]
    bind: IpAddr,

    #[arg(
        long,
        value_name = "URL",
        help = "The origin the instance names itself by in every URL it hands out, such as http://10.0.2.2:8080 for an Android emulator"
    )]
    public_origin: Option<String>,

    #[arg(
        long,
        value_name = "FILE",
        help = "Load sessions, approvals, schedules, agents, notifications, documents, pairing codes, the clients section, the member and mode policies and the Android package from one JSON file"
    )]
    phone_script: Option<PathBuf>,

    #[arg(long)]
    script: Option<PathBuf>,

    #[arg(long)]
    verdicts: Option<PathBuf>,

    #[arg(long = "messages-model", value_name = "MODEL_ID")]
    messages_models: Vec<String>,

    #[arg(long = "chat-model", value_name = "MODEL_ID")]
    chat_models: Vec<String>,

    #[arg(
        long,
        value_name = "TOKENS",
        help = "The context window advertised for every model"
    )]
    context_window: Option<u64>,

    #[arg(
        long,
        value_name = "TEXT",
        help = "The reply to every session-title call, which then takes no turn"
    )]
    title_reply: Option<String>,

    #[arg(
        long,
        value_name = "PLUGIN_ID",
        help = "List a plugin that owns the governance hooks, so verdicts are asked"
    )]
    governance_plugin: Option<String>,

    #[arg(
        long,
        value_enum,
        value_name = "FAULT",
        help = "Serve the manifest with this fault"
    )]
    manifest_fault: Option<ManifestFault>,

    #[arg(
        long,
        value_name = "TEXT",
        help = "The personal access token the instance accepts, in place of the fixture's"
    )]
    pat: Option<String>,

    #[arg(
        long = "document",
        value_name = "PATH=FILE",
        value_parser = seeded_document,
        help = "Start the Drive store with a document at PATH holding the bytes of FILE"
    )]
    documents: Vec<SeededDocument>,

    #[arg(
        long,
        value_name = "FILE",
        help = "Sign with the keys in FILE, writing new ones there when it does not exist"
    )]
    keys: Option<PathBuf>,

    #[arg(
        long = "extension",
        value_name = "ID",
        value_parser = host_extension,
        help = "Enable the host extension ID for the harness host in the manifest"
    )]
    extensions: Vec<HostExtensionId>,

    #[arg(
        long = "harness-release",
        value_name = "VERSION=FILE",
        value_parser = seeded_release,
        help = "Serve the bytes of FILE as harness release VERSION on the harness feed"
    )]
    harness_release: Option<SeededRelease>,

    #[arg(
        long = "harness-release-notes",
        value_name = "FILE",
        requires = "harness_release",
        help = "The Markdown notes the harness feed serves with the release"
    )]
    harness_release_notes: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let script = match &cli.script {
        Some(path) => ModelScript::from_file(path)?,
        None => ModelScript::empty(),
    };
    let verdict = match &cli.verdicts {
        Some(path) => VerdictScript::from_file(path)?,
        None => VerdictScript::allow_all(),
    };
    let models = cli
        .messages_models
        .into_iter()
        .map(ModelFixture::messages)
        .chain(cli.chat_models.into_iter().map(ModelFixture::chat))
        .map(|model| match cli.context_window {
            Some(tokens) => model.context_window(tokens),
            None => model,
        });

    let manifest = match cli.governance_plugin {
        Some(id) => ManifestFixture::minimal().with_plugin(PluginFixture::governance(id)),
        None => ManifestFixture::minimal(),
    };
    let manifest = match cli.manifest_fault {
        Some(fault) => manifest.with_fault(fault),
        None => manifest,
    };
    let manifest = cli
        .extensions
        .into_iter()
        .fold(manifest, ManifestFixture::with_extension);
    let mut builder = ScriptedInstance::builder()
        .port(cli.port)
        .bind(cli.bind)
        .manifest(manifest)
        .models(models)
        .verdict(verdict)
        .script(script);
    if let Some(reply) = cli.title_reply {
        builder = builder.title_reply(reply);
    }
    if let Some(pat) = cli.pat {
        builder = builder.pat(TestPat::new(pat));
    }
    if let Some(path) = cli.keys {
        builder = builder.keys(path);
    }
    if let Some(origin) = cli.public_origin {
        builder = builder.public_origin(origin);
    }
    if let Some(path) = cli.phone_script {
        let script = PhoneScript::from_file(&path)
            .with_context(|| format!("failed to load the phone script {}", path.display()))?;
        builder = builder.phone_script(script)?;
    }
    for document in cli.documents {
        let bytes = std::fs::read(&document.file)
            .with_context(|| format!("failed to read {}", document.file.display()))?;
        builder = builder.document(document.path, bytes);
    }
    if let Some(release) = cli.harness_release {
        let bytes = std::fs::read(&release.file)
            .with_context(|| format!("failed to read {}", release.file.display()))?;
        let notes = match &cli.harness_release_notes {
            Some(path) => Some(
                std::fs::read_to_string(path)
                    .with_context(|| format!("failed to read {}", path.display()))?,
            ),
            None => None,
        };
        builder = builder.harness_release(HarnessRelease {
            version: release.version,
            bytes,
            notes,
        });
    }
    let instance = builder
        .start()
        .await
        .context("failed to start the scripted instance")?;

    let ready = Ready {
        base_url: instance.base_url(),
        local_url: instance.local_url(),
        pat: instance.pat().as_str(),
    };
    println!("{}", serde_json::to_string(&ready)?);

    tokio::signal::ctrl_c()
        .await
        .context("failed to listen for the interrupt signal")?;
    instance.shutdown().await?;
    Ok(())
}
