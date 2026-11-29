use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use async_trait::async_trait;
use collections::HashMap;
use release_channel::{AppCommitSha, AppVersion, ReleaseChannel};
use semver::Version as SemanticVersion;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::{Duration, Instant};
use std::{
    path::{Path, PathBuf},
    pin::pin,
    sync::Arc,
};
use util::command::Stdio;
use util::redact::{is_valid_environment_name, redact_command};
use util::shell::ShellKind;
use util::{
    paths::{PathStyle, RemotePathBuf},
    rel_path::RelPath,
};

use futures::channel::mpsc::{Sender, UnboundedReceiver, UnboundedSender};
use futures::future::{self, Either};
use futures::{StreamExt, TryStreamExt};
use gpui::{App, AppContext, AsyncApp, BackgroundExecutor, FutureExt, Task};
use rpc::proto::Envelope;

use crate::{
    RemoteClientDelegate, RemoteConnection, RemoteConnectionOptions, RemoteConnectionStatus,
    RemoteOs, RemotePlatform,
    remote_client::{CommandTemplate, Interactive},
    transport::parse_platform,
};

#[derive(
    Debug,
    Default,
    Clone,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct DockerConnectionOptions {
    pub name: String,
    pub container_id: String,
    pub remote_user: String,
    pub upload_binary_over_docker_exec: bool,
    pub use_podman: bool,
    pub remote_env: BTreeMap<String, String>,
}

pub(crate) struct DockerExecConnection {
    remote_dir_for_server: String,
    remote_binary_relpath: Option<Arc<RelPath>>,
    connection_options: DockerConnectionOptions,
    remote_platform: Option<RemotePlatform>,
    path_style: Option<PathStyle>,
    shell: String,
}

impl DockerExecConnection {
    pub async fn new(
        connection_options: DockerConnectionOptions,
        delegate: Arc<dyn RemoteClientDelegate>,
        cx: &mut AsyncApp,
    ) -> Result<Self> {
        let mut this = Self {
            remote_dir_for_server: "/".to_owned(),
            remote_binary_relpath: None,
            connection_options,
            remote_platform: None,
            path_style: None,
            shell: "sh".to_owned(),
        };
        let (release_channel, version, commit) = cx.update(|cx| {
            (
                ReleaseChannel::global(cx),
                AppVersion::global(cx),
                AppCommitSha::try_global(cx),
            )
        });
        let remote_platform = this.check_remote_platform().await?;

        this.path_style = match remote_platform.os {
            RemoteOs::Windows => Some(PathStyle::Windows),
            _ => Some(PathStyle::Posix),
        };

        this.remote_platform = Some(remote_platform);
        log::info!("Remote platform discovered: {:?}", this.remote_platform);

        this.shell = this.discover_shell().await;
        log::info!("Remote shell discovered: {}", this.shell);

        this.remote_dir_for_server = this.docker_user_home_dir().await?.trim().to_owned();

        this.remote_binary_relpath = Some(
            this.ensure_server_binary(
                &delegate,
                release_channel,
                version,
                &this.remote_dir_for_server,
                commit,
                cx,
            )
            .await?,
        );

        Ok(this)
    }

    fn docker_cli(&self) -> &str {
        if self.connection_options.use_podman {
            "podman"
        } else {
            "docker"
        }
    }

    async fn discover_shell(&self) -> String {
        let default_shell = "sh";
        match self
            .run_docker_exec("sh", None, &Default::default(), &["-c", "echo $SHELL"])
            .await
        {
            Ok(shell) => match shell.trim() {
                "" => {
                    log::info!("$SHELL is not set, checking passwd for user");
                }
                shell => {
                    return shell.to_owned();
                }
            },
            Err(e) => {
                log::error!("Failed to get $SHELL: {e}. Checking passwd for user");
            }
        }

        match self
            .run_docker_exec(
                "sh",
                None,
                &Default::default(),
                &["-c", "getent passwd \"$(id -un)\" | cut -d: -f7"],
            )
            .await
        {
            Ok(shell) => match shell.trim() {
                "" => {
                    log::info!("No shell found in passwd, falling back to {default_shell}");
                }
                shell => {
                    return shell.to_owned();
                }
            },
            Err(e) => {
                log::info!("Error getting shell from passwd: {e}. Falling back to {default_shell}");
            }
        }
        default_shell.to_owned()
    }

    async fn check_remote_platform(&self) -> Result<RemotePlatform> {
        let uname = self
            .run_docker_exec("uname", None, &Default::default(), &["-sm"])
            .await?;
        parse_platform(&uname)
    }

    async fn remote_server_version(
        &self,
        remote_binary_path: &RelPath,
        remote_dir_for_server: &str,
    ) -> Result<String> {
        self.run_docker_exec(
            &remote_binary_path.display(self.path_style()),
            Some(remote_dir_for_server),
            &Default::default(),
            &["version"],
        )
        .await
    }

    async fn validate_installed_server_binary(
        &self,
        remote_binary_path: &RelPath,
        remote_dir_for_server: &str,
        release_channel: ReleaseChannel,
        version: &SemanticVersion,
        commit: Option<&AppCommitSha>,
    ) -> Result<()> {
        let remote_version = self
            .remote_server_version(remote_binary_path, remote_dir_for_server)
            .await
            .with_context(|| {
                format!(
                    "running the installed remote server at {remote_binary_path:?} to check its version"
                )
            })?;
        super::ensure_remote_server_version_matches(
            release_channel,
            version,
            commit,
            &remote_version,
        )
        .with_context(|| {
            format!("validating the installed remote server at {remote_binary_path:?}")
        })
    }

    async fn ensure_server_binary(
        &self,
        delegate: &Arc<dyn RemoteClientDelegate>,
        release_channel: ReleaseChannel,
        version: SemanticVersion,
        remote_dir_for_server: &str,
        commit: Option<AppCommitSha>,
        cx: &mut AsyncApp,
    ) -> Result<Arc<RelPath>> {
        let remote_platform = self
            .remote_platform
            .context("No remote platform defined; cannot proceed.")?;

        let version_str =
            super::remote_server_binary_version(release_channel, &version, commit.as_ref());
        let binary_name =
            paths::remote_server_binary_name(release_channel.dev_name(), &version_str, false);
        let dst_path = paths::remote_server_dir_relative().join(RelPath::unix(&binary_name)?);

        let binary_exists_on_server = match self
            .remote_server_version(&dst_path, remote_dir_for_server)
            .await
        {
            Ok(remote_version) => {
                let matches = super::remote_server_version_matches(
                    release_channel,
                    &version,
                    commit.as_ref(),
                    &remote_version,
                );
                if !matches {
                    log::info!(
                        "remote server binary at {:?} has version {:?}, expected client version {:?}; replacing it",
                        dst_path,
                        remote_version.trim(),
                        version_str,
                    );
                }
                matches
            }
            Err(error) => {
                log::debug!(
                    "remote server binary at {:?} is unavailable: {error:#}",
                    dst_path
                );
                false
            }
        };
        #[cfg(any(debug_assertions, feature = "build-remote-server-binary"))]
        if let Some(remote_server_path) = super::build_remote_server_from_source(
            &remote_platform,
            delegate.as_ref(),
            binary_exists_on_server,
            cx,
        )
        .await?
        {
            let tmp_path = paths::remote_server_dir_relative().join(RelPath::unix(&format!(
                "download-{}-{}",
                std::process::id(),
                remote_server_path
                    .file_name()
                    .ok_or_else(|| anyhow!("remote server path has no file name"))?
                    .to_string_lossy()
            ))?);
            self.upload_local_server_binary(
                &remote_server_path,
                &tmp_path,
                &remote_dir_for_server,
                delegate,
                cx,
            )
            .await?;
            self.extract_server_binary(&dst_path, &tmp_path, &remote_dir_for_server, delegate, cx)
                .await?;
            self.validate_installed_server_binary(
                &dst_path,
                remote_dir_for_server,
                release_channel,
                &version,
                commit.as_ref(),
            )
            .await?;
            return Ok(dst_path);
        }

        if binary_exists_on_server {
            return Ok(dst_path);
        }

        if let Some(embedded) = super::materialize_embedded_remote_server(remote_platform)? {
            let tmp_path_gz = paths::remote_server_dir_relative().join(RelPath::unix(&format!(
                "{}-download-{}.gz",
                binary_name,
                std::process::id()
            ))?);
            self.upload_local_server_binary(
                embedded.path(),
                &tmp_path_gz,
                &remote_dir_for_server,
                delegate,
                cx,
            )
            .await
            .context("uploading embedded server binary")?;
            self.extract_server_binary(
                &dst_path,
                &tmp_path_gz,
                &remote_dir_for_server,
                delegate,
                cx,
            )
            .await
            .context("extracting embedded server binary")?;
            self.validate_installed_server_binary(
                &dst_path,
                remote_dir_for_server,
                release_channel,
                &version,
                commit.as_ref(),
            )
            .await?;
            return Ok(dst_path);
        }

        anyhow::bail!(
            "no embedded remote server for {}-{} and no remote server exists at ({:?})",
            remote_platform.os,
            remote_platform.arch,
            dst_path
        )
    }

    async fn docker_user_home_dir(&self) -> Result<String> {
        let inner_program = self.shell();
        self.run_docker_exec(
            &inner_program,
            None,
            &Default::default(),
            &["-c", "echo $HOME"],
        )
        .await
    }

    async fn extract_server_binary(
        &self,
        dst_path: &RelPath,
        tmp_path: &RelPath,
        remote_dir_for_server: &str,
        delegate: &Arc<dyn RemoteClientDelegate>,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        delegate.set_status(
            Some(RemoteConnectionStatus::ExtractingRemoteDevelopmentServer),
            cx,
        );
        let server_mode = 0o755;

        let shell_kind = ShellKind::Posix;
        let orig_tmp_path = tmp_path.display(self.path_style());
        let server_mode = format!("{:o}", server_mode);
        let server_mode = shell_kind
            .try_quote(&server_mode)
            .context("shell quoting")?;
        let dst_path = dst_path.display(self.path_style());
        let dst_path = shell_kind.try_quote(&dst_path).context("shell quoting")?;
        let script = if let Some(tmp_path) = orig_tmp_path.strip_suffix(".gz") {
            let orig_tmp_path = shell_kind
                .try_quote(&orig_tmp_path)
                .context("shell quoting")?;
            let tmp_path = shell_kind.try_quote(&tmp_path).context("shell quoting")?;
            format!(
                "gunzip -f {orig_tmp_path} && chmod {server_mode} {tmp_path} && mv {tmp_path} {dst_path}",
            )
        } else {
            let orig_tmp_path = shell_kind
                .try_quote(&orig_tmp_path)
                .context("shell quoting")?;
            format!("chmod {server_mode} {orig_tmp_path} && mv {orig_tmp_path} {dst_path}",)
        };
        let args = shell_kind.args_for_shell(false, script.clone());
        self.run_docker_exec(
            "sh",
            Some(&remote_dir_for_server),
            &Default::default(),
            &args,
        )
        .await?;
        Ok(())
    }

    async fn upload_local_server_binary(
        &self,
        src_path: &Path,
        tmp_path_gz: &RelPath,
        remote_dir_for_server: &str,
        delegate: &Arc<dyn RemoteClientDelegate>,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        if let Some(parent) = tmp_path_gz.parent() {
            self.run_docker_exec(
                "mkdir",
                Some(remote_dir_for_server),
                &Default::default(),
                &["-p", parent.display(self.path_style()).as_ref()],
            )
            .await?;
        }

        let src_stat = smol::fs::metadata(&src_path).await?;
        let size = src_stat.len();

        let t0 = Instant::now();
        delegate.set_status(
            Some(RemoteConnectionStatus::UploadingRemoteDevelopmentServer),
            cx,
        );
        log::info!(
            "uploading remote development server to {:?} ({}kb)",
            tmp_path_gz,
            size / 1024
        );
        self.upload_file(src_path, tmp_path_gz, remote_dir_for_server, cx)
            .await
            .context("failed to upload server binary")?;
        log::info!("uploaded remote development server in {:?}", t0.elapsed());
        Ok(())
    }

    /// Uploads the regular files under `src_path` to the same paths under `dst_path`
    /// as the remote user, creating files with mode 600 and directories with mode 700;
    /// symlinks to files are uploaded as copies of their targets,
    /// other entries are not supported, and empty directories are not created.
    async fn upload_directory_as_remote_user(
        docker_cli: String,
        connection_options: DockerConnectionOptions,
        src_path: PathBuf,
        dst_path: String,
        executor: BackgroundExecutor,
    ) -> Result<()> {
        // More parallel podman --remote calls over SSH, as Podman machine makes,
        // start failing at sshd's default MaxStartups of 10.
        const MAX_CONCURRENT_UPLOADS: usize = 4;
        let mut files = Vec::new();
        let mut pending = vec![(src_path, dst_path)];
        while let Some((local_directory, remote_directory)) = pending.pop() {
            let mut entries = smol::fs::read_dir(&local_directory)
                .await
                .with_context(|| format!("failed to read {local_directory:?}"))?;
            while let Some(entry) = entries.next().await {
                let entry = entry?;
                let remote_path =
                    format!("{remote_directory}/{}", entry.file_name().to_string_lossy());
                if entry.file_type().await?.is_dir() {
                    pending.push((entry.path(), remote_path));
                } else {
                    files.push((entry.path(), remote_path));
                }
            }
        }

        let docker_cli = docker_cli.as_str();
        let connection_options = &connection_options;
        let executor = &executor;
        futures::stream::iter(files.into_iter().map(anyhow::Ok))
            .try_for_each_concurrent(
                MAX_CONCURRENT_UPLOADS,
                |(local_path, remote_path)| async move {
                    Self::upload_file_as_remote_user(
                        docker_cli,
                        connection_options,
                        &local_path,
                        &remote_path,
                        executor,
                        EXIT_AFTER_UPLOAD_TIMEOUT,
                    )
                    .await
                },
            )
            .await
    }

    async fn upload_file_as_remote_user(
        docker_cli: &str,
        connection_options: &DockerConnectionOptions,
        src_path: &Path,
        dst_path: &str,
        executor: &BackgroundExecutor,
        exit_timeout: Duration,
    ) -> Result<()> {
        let file = smol::fs::File::open(src_path)
            .await
            .with_context(|| format!("failed to read {src_path:?}"))?;
        // OrbStack can lose the end of an empty docker exec -i stdin
        // and leave cat waiting forever.
        let content = if file.metadata().await?.len() == 0 {
            None
        } else {
            Some(file)
        };
        let mut command = util::command::new_command(docker_cli);
        command
            .kill_on_drop(true)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .arg("exec");
        if content.is_some() {
            command.stdin(Stdio::piped()).arg("-i");
        } else {
            command.stdin(Stdio::null());
        }
        command.args([
            "-u",
            connection_options.remote_user.as_str(),
            connection_options.container_id.as_str(),
            "sh",
            "-c",
            r#"umask 077 && mkdir -p "${1%/*}" && cat > "$1""#,
            "sh",
            dst_path,
        ]);
        async move {
            let mut child = command.spawn()?;
            let stdin = child.stdin.take();
            let copy = pin!(async move {
                if let Some(content) = content {
                    let mut stdin = stdin.context("failed to open the stdin of docker exec")?;
                    futures::io::copy(content, &mut stdin).await?;
                }
                anyhow::Ok(())
            });
            let output = pin!(child.output());
            let (written, output) = match future::select(copy, output).await {
                Either::Left((written, output)) => {
                    let Ok(output) = output.with_timeout(exit_timeout, executor).await else {
                        written?;
                        anyhow::bail!(
                            "{docker_cli} exec did not exit within {exit_timeout:?} after its input was closed"
                        );
                    };
                    (written, output)
                }
                Either::Right((output, copy)) => (copy.await, output),
            };
            let output = output?;
            let status = output.status;
            if !status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                anyhow::bail!("{docker_cli} exec ({status}): {}", stderr.trim());
            }
            written
        }
        .await
        .with_context(|| format!("failed to upload {src_path:?} -> {dst_path}"))
    }

    async fn upload_file(
        &self,
        src_path: &Path,
        dest_path: &RelPath,
        remote_dir_for_server: &str,
        cx: &AsyncApp,
    ) -> Result<()> {
        log::debug!("uploading file {:?} to {:?}", src_path, dest_path);

        let dest_path_str = dest_path.display(self.path_style());
        let full_server_path = format!("{}/{}", remote_dir_for_server, dest_path_str);

        let docker_cli = self.docker_cli().to_string();
        let connection_options = self.connection_options.clone();
        let src_path = src_path.to_path_buf();
        let executor = cx.background_executor().clone();
        cx.background_spawn(async move {
            Self::upload_file_as_remote_user(
                &docker_cli,
                &connection_options,
                &src_path,
                &full_server_path,
                &executor,
                EXIT_AFTER_UPLOAD_TIMEOUT,
            )
            .await
        })
        .await
    }

    async fn run_docker_command(
        &self,
        subcommand: &str,
        args: &[impl AsRef<str>],
    ) -> Result<String> {
        let mut command = util::command::new_command(self.docker_cli());
        command.arg(subcommand);
        for arg in args {
            command.arg(arg.as_ref());
        }
        let output = command.output().await?;
        log::debug!(
            "{}: {:?}",
            redact_arguments(self.docker_cli(), subcommand, args),
            output.status
        );
        if !output.status.success() {
            anyhow::bail!(docker_command_error(
                self.docker_cli(),
                subcommand,
                args,
                &String::from_utf8_lossy(&output.stderr),
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn docker_exec_arguments(
        &self,
        inner_program: &str,
        working_directory: Option<&str>,
        env: &HashMap<String, String>,
        program_args: &[impl AsRef<str>],
    ) -> Vec<String> {
        let mut args = match working_directory {
            Some(dir) => vec!["-w".to_owned(), dir.to_owned()],
            None => vec![],
        };

        args.push("-u".to_owned());
        args.push(self.connection_options.remote_user.clone());

        push_environment(&mut args, &self.connection_options.remote_env);
        push_environment(&mut args, env);

        args.push(self.connection_options.container_id.clone());
        args.push(inner_program.to_owned());

        for arg in program_args {
            args.push(arg.as_ref().to_owned());
        }
        args
    }

    async fn run_docker_exec(
        &self,
        inner_program: &str,
        working_directory: Option<&str>,
        env: &HashMap<String, String>,
        program_args: &[impl AsRef<str>],
    ) -> Result<String> {
        let args = self.docker_exec_arguments(inner_program, working_directory, env, program_args);
        self.run_docker_command("exec", args.as_ref()).await
    }
}

#[async_trait(?Send)]
impl RemoteConnection for DockerExecConnection {
    fn has_wsl_interop(&self) -> bool {
        false
    }
    fn start_proxy(
        &self,
        unique_identifier: String,
        reconnect: bool,
        incoming_tx: UnboundedSender<Envelope>,
        outgoing_rx: UnboundedReceiver<Envelope>,
        connection_activity_tx: Sender<()>,
        delegate: Arc<dyn RemoteClientDelegate>,
        cx: &mut AsyncApp,
    ) -> Task<Result<i32>> {
        delegate.set_status(Some(RemoteConnectionStatus::StartingProxy), cx);

        let Some(remote_binary_relpath) = self.remote_binary_relpath.clone() else {
            return Task::ready(Err(anyhow!("Remote binary path not set")));
        };

        let mut docker_args = vec!["exec".to_owned()];

        push_environment(&mut docker_args, &self.connection_options.remote_env);
        for env_var in ["RUST_LOG", "RUST_BACKTRACE", "ZZZ_GENERATE_MINIDUMPS"] {
            if let Ok(value) = std::env::var(env_var) {
                docker_args.push("-e".to_owned());
                docker_args.push(format!("{env_var}={value}"));
            }
        }

        docker_args.extend([
            "-u".to_owned(),
            self.connection_options.remote_user.clone(),
            "-w".to_owned(),
            self.remote_dir_for_server.clone(),
            "-i".to_owned(),
            self.connection_options.container_id.clone(),
        ]);

        let val = remote_binary_relpath
            .display(self.path_style())
            .into_owned();
        docker_args.push(val);
        docker_args.push("proxy".to_owned());
        docker_args.push("--identifier".to_owned());
        docker_args.push(unique_identifier);
        if reconnect {
            docker_args.push("--reconnect".to_owned());
        }
        let mut command = util::command::new_command(self.docker_cli());
        command
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .args(docker_args);

        let Ok(child) = command.spawn() else {
            return Task::ready(Err(anyhow::anyhow!(
                "Failed to start remote server process"
            )));
        };

        cx.spawn(async move |cx| {
            super::handle_rpc_messages_over_child_process_stdio(
                child,
                incoming_tx,
                outgoing_rx,
                connection_activity_tx,
                cx,
            )
            .await
            .and_then(|status| {
                if status != 0 {
                    anyhow::bail!("Remote server exited with status {status}");
                }
                Ok(0)
            })
        })
    }

    fn upload_directory(
        &self,
        src_path: PathBuf,
        dest_path: RemotePathBuf,
        cx: &App,
    ) -> Task<Result<()>> {
        let upload_task = Self::upload_directory_as_remote_user(
            self.docker_cli().to_string(),
            self.connection_options.clone(),
            src_path,
            dest_path.to_string(),
            cx.background_executor().clone(),
        );

        cx.background_spawn(upload_task)
    }

    async fn kill(&self) -> Result<()> {
        Ok(())
    }

    fn has_been_killed(&self) -> bool {
        false
    }

    fn build_command(
        &self,
        program: Option<String>,
        args: &[String],
        env: &HashMap<String, String>,
        working_dir: Option<String>,
        _port_forward: Option<(u16, String, u16)>,
        interactive: Interactive,
    ) -> Result<CommandTemplate> {
        let mut parsed_working_dir = None;

        let path_style = self.path_style();

        if let Some(working_dir) = working_dir {
            let working_dir = RemotePathBuf::new(working_dir, path_style).to_string();

            const TILDE_PREFIX: &'static str = "~/";
            if working_dir.starts_with(TILDE_PREFIX) {
                let working_dir = working_dir.trim_start_matches('~').trim_start_matches('/');
                parsed_working_dir =
                    Some(format!("{}/{}", self.remote_dir_for_server, working_dir));
            } else {
                parsed_working_dir = Some(working_dir);
            }
        }

        let mut inner_program = Vec::new();

        if let Some(program) = program {
            inner_program.push(program);
            for arg in args {
                inner_program.push(arg.clone());
            }
        } else {
            inner_program.push(self.shell());
            inner_program.push("-l".to_owned());
        }

        let mut docker_args = vec![
            "exec".to_owned(),
            "-u".to_owned(),
            self.connection_options.remote_user.clone(),
        ];

        if let Some(parsed_working_dir) = parsed_working_dir {
            docker_args.push("-w".to_owned());
            docker_args.push(parsed_working_dir);
        }

        push_environment(&mut docker_args, &self.connection_options.remote_env);
        push_environment(&mut docker_args, env);

        match interactive {
            Interactive::Yes => docker_args.push("-it".to_owned()),
            Interactive::No => docker_args.push("-i".to_owned()),
        }
        docker_args.push(self.connection_options.container_id.clone());

        docker_args.append(&mut inner_program);

        Ok(CommandTemplate {
            program: self.docker_cli().to_owned(),
            args: docker_args,
            // Docker-exec pipes in environment via the "-e" argument
            env: Default::default(),
        })
    }

    fn build_forward_ports_command(
        &self,
        _forwards: Vec<(u16, String, u16)>,
    ) -> Result<CommandTemplate> {
        Err(anyhow::anyhow!("Not currently supported for docker_exec"))
    }

    fn connection_options(&self) -> RemoteConnectionOptions {
        RemoteConnectionOptions::Docker(self.connection_options.clone())
    }

    fn path_style(&self) -> PathStyle {
        self.path_style.unwrap_or(PathStyle::Posix)
    }

    fn shell(&self) -> String {
        self.shell.clone()
    }

    fn default_system_shell(&self) -> String {
        String::from("/bin/sh")
    }
}

const EXIT_AFTER_UPLOAD_TIMEOUT: Duration = Duration::from_mins(10);

fn push_environment<'a>(
    args: &mut Vec<String>,
    environment: impl IntoIterator<Item = (&'a String, &'a String)>,
) {
    for (name, value) in environment {
        if !is_valid_environment_name(name) {
            log::warn!("Skipping environment variable with invalid name");
            continue;
        }
        args.push("-e".to_owned());
        args.push(format!("{name}={value}"));
    }
}

fn redact_arguments(docker_cli: &str, subcommand: &str, args: &[impl AsRef<str>]) -> String {
    let mut redacted = format!("{docker_cli:?} {subcommand:?}");
    let mut next_argument_is_environment = false;

    for argument in args {
        let argument = argument.as_ref();
        let argument = if next_argument_is_environment {
            next_argument_is_environment = false;
            redact_environment(argument)
        } else if argument == "-e" {
            next_argument_is_environment = true;
            argument.to_owned()
        } else {
            redact_command(argument)
        };
        write!(redacted, " {argument:?}").expect("invariant: writing to a String cannot fail");
    }

    redacted
}

fn docker_command_error(
    docker_cli: &str,
    subcommand: &str,
    args: &[impl AsRef<str>],
    stderr: &str,
) -> String {
    format!(
        "failed to run command {}: {}",
        redact_arguments(docker_cli, subcommand, args),
        redact_command(stderr)
    )
}

fn redact_environment(assignment: &str) -> String {
    match assignment.split_once('=') {
        Some((name, _)) => format!("{name}=<redacted>"),
        None => assignment.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn redacts_forwarded_env() {
        let connection = connection(&[
            ("DATABASE_URL", "postgres://user:password@host/db"),
            ("GH_TOKEN", "ghp_supersecret"),
            ("PATH", "/usr/bin"),
            ("lowercase_token", "secret"),
        ]);

        assert_eq!(
            redacted_docker_exec(&connection, &[], &["-c", "echo hi"]),
            concat!(
                "\"docker\" \"exec\" \"-w\" \"/workspace\" \"-u\" \"user\"",
                " \"-e\" \"DATABASE_URL=<redacted>\" \"-e\" \"GH_TOKEN=<redacted>\"",
                " \"-e\" \"PATH=<redacted>\" \"-e\" \"lowercase_token=<redacted>\"",
                " \"container_id\" \"sh\" \"-c\" \"echo hi\""
            )
        );
    }

    #[test]
    fn preserves_argument_boundaries_and_escapes_control_characters() {
        let connection = connection(&[]);

        assert_eq!(
            redacted_docker_exec(&connection, &[], &["-c", "first argument\nsecond argument"]),
            concat!(
                "\"docker\" \"exec\" \"-w\" \"/workspace\" \"-u\" \"user\"",
                " \"container_id\" \"sh\" \"-c\" \"first argument\\nsecond argument\""
            )
        );
    }

    #[test]
    fn redacts_assignments_in_command_arguments() {
        assert_eq!(
            redact_arguments(
                "docker",
                "exec",
                &["container_id", "sh", "-c", "GH_TOKEN=ghp_supersecret run"]
            ),
            concat!(
                "\"docker\" \"exec\" \"container_id\" \"sh\" \"-c\"",
                " \"GH_TOKEN=\\\"[REDACTED]\\\" run\""
            )
        );
    }

    #[test]
    fn redacts_failure_message() {
        let connection = connection(&[("API_KEY", "remote-secret")]);
        let env = [("COMMAND_SECRET".to_string(), "command-secret".to_string())]
            .into_iter()
            .collect::<HashMap<_, _>>();
        let args = connection.docker_exec_arguments("sh", None, &env, &["-c", "echo hi"]);

        assert_eq!(
            docker_command_error(
                connection.docker_cli(),
                "exec",
                &args,
                "sh: 1: /usr/local/cargo/bin/zzz-remote-server: not found\nGH_TOKEN=ghp_supersecret run",
            ),
            concat!(
                "failed to run command \"docker\" \"exec\" \"-u\" \"user\"",
                " \"-e\" \"API_KEY=<redacted>\" \"-e\" \"COMMAND_SECRET=<redacted>\"",
                " \"container_id\" \"sh\" \"-c\" \"echo hi\"",
                ": sh: 1: /usr/local/cargo/bin/zzz-remote-server: not found\nGH_TOKEN=\"[REDACTED]\" run"
            )
        );
    }

    #[test]
    fn skips_invalid_env_names() {
        let connection = connection(&[
            ("", "empty"),
            ("NAME=VALUE", "equals"),
            ("LINE\nBREAK", "newline"),
            ("NAME\0NUL", "nul"),
            ("GH_TOKEN", "ghp_supersecret"),
        ]);
        let env = HashMap::default();
        let program_args = Vec::<&str>::new();
        let args = connection.docker_exec_arguments("sh", None, &env, &program_args);

        assert_eq!(
            args,
            vec![
                "-u",
                "user",
                "-e",
                "GH_TOKEN=ghp_supersecret",
                "container_id",
                "sh"
            ]
        );
    }

    #[test]
    fn uses_podman_cli() {
        let mut connection = connection(&[("GH_TOKEN", "ghp_supersecret")]);
        connection.connection_options.use_podman = true;

        assert_eq!(
            redacted_docker_exec(&connection, &[], &[]),
            concat!(
                "\"podman\" \"exec\" \"-w\" \"/workspace\" \"-u\" \"user\"",
                " \"-e\" \"GH_TOKEN=<redacted>\" \"container_id\" \"sh\""
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn uploads_as_the_remote_user() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let extension = directory.path().join("extension");
        let language = extension.join("languages").join("rust");
        std::fs::create_dir_all(&language)?;
        std::fs::write(extension.join("extension.toml"), "id = \"rust\"")?;
        std::fs::write(language.join("config.toml"), "name = \"Rust\"")?;
        std::fs::write(extension.join("extension.wasm"), "")?;
        let large_server = directory.path().join("large-server.gz");
        std::fs::write(&large_server, vec![0; 1 << 22])?;
        let remote_home = directory.path().join("remote home");
        let remote_server = remote_home
            .join(".zed_server")
            .join("server.gz")
            .to_string_lossy()
            .into_owned();
        let remote_extension = remote_home.join("uploads").join("rust");
        let mut connection_options = connection(&[]).connection_options;
        connection_options.remote_user = "user:group".to_string();
        let executor = BackgroundExecutor::new(Arc::new(gpui::TestDispatcher::new(0)));
        let logged_calls = |docker_cli: &str| -> Result<Vec<Vec<String>>> {
            let mut calls = std::fs::read_dir(format!("{docker_cli}.calls"))?
                .map(|entry| {
                    Ok(std::fs::read_to_string(entry?.path())?
                        .lines()
                        .map(String::from)
                        .collect::<Vec<_>>())
                })
                .collect::<Result<Vec<_>>>()?;
            calls.sort();
            Ok(calls)
        };
        let call = |arguments: &[&str]| {
            arguments
                .iter()
                .map(|argument| argument.to_string())
                .collect::<Vec<_>>()
        };
        let upload_script = r#"umask 077 && mkdir -p "${1%/*}" && cat > "$1""#;
        let run_in_place = "shift\n[ \"$1\" = -i ] && shift\nshift 3\numask 0\nexec \"$@\"\n";

        let directory_docker_cli =
            fake_docker_cli(&directory.path().join("directory"), run_in_place)?;
        let remote_extension_path = remote_extension.to_string_lossy().into_owned();
        let remote_rust_path = format!("{remote_extension_path}/languages/rust");
        assert_eq!(
            smol::block_on(DockerExecConnection::upload_directory_as_remote_user(
                directory_docker_cli.clone(),
                connection_options.clone(),
                extension,
                remote_extension_path.clone(),
                executor.clone(),
            ))
            .map_err(|error| format!("{error:#}")),
            Ok(())
        );
        let mut expected_calls = vec![
            call(&[
                "exec",
                "-i",
                "-u",
                "user:group",
                "container_id",
                "sh",
                "-c",
                upload_script,
                "sh",
                &format!("{remote_extension_path}/extension.toml"),
            ]),
            call(&[
                "exec",
                "-u",
                "user:group",
                "container_id",
                "sh",
                "-c",
                upload_script,
                "sh",
                &format!("{remote_extension_path}/extension.wasm"),
            ]),
            call(&[
                "exec",
                "-i",
                "-u",
                "user:group",
                "container_id",
                "sh",
                "-c",
                upload_script,
                "sh",
                &format!("{remote_rust_path}/config.toml"),
            ]),
        ];
        expected_calls.sort();
        assert_eq!(logged_calls(&directory_docker_cli)?, expected_calls);
        assert_eq!(
            [
                std::fs::read_to_string(remote_extension.join("extension.toml"))?,
                std::fs::read_to_string(remote_extension.join("extension.wasm"))?,
                std::fs::read_to_string(
                    remote_extension
                        .join("languages")
                        .join("rust")
                        .join("config.toml")
                )?,
            ],
            ["id = \"rust\"", "", "name = \"Rust\""]
        );
        assert_eq!(
            [
                std::fs::metadata(&remote_rust_path)?.permissions().mode() & 0o777,
                std::fs::metadata(format!("{remote_rust_path}/config.toml"))?
                    .permissions()
                    .mode()
                    & 0o777,
            ],
            [0o700, 0o600]
        );

        let failing_docker_cli = fake_docker_cli(
            &directory.path().join("failing"),
            "echo 'exit 1' >&2\nexit 1\n",
        )?;
        assert_eq!(
            smol::block_on(DockerExecConnection::upload_file_as_remote_user(
                &failing_docker_cli,
                &connection_options,
                &large_server,
                &remote_server,
                &executor,
                EXIT_AFTER_UPLOAD_TIMEOUT,
            ))
            .map_err(|error| format!("{error:#}")),
            Err(format!(
                "failed to upload {large_server:?} -> {remote_server}: {failing_docker_cli} exec (exit status: 1): exit 1"
            ))
        );

        let quiet_docker_cli = fake_docker_cli(&directory.path().join("quiet"), "exit 0\n")?;
        assert_eq!(
            smol::block_on(DockerExecConnection::upload_file_as_remote_user(
                &quiet_docker_cli,
                &connection_options,
                &large_server,
                &remote_server,
                &executor,
                EXIT_AFTER_UPLOAD_TIMEOUT,
            ))
            .map_err(|error| format!("{error:#}")),
            Err(format!(
                "failed to upload {large_server:?} -> {remote_server}: Broken pipe (os error 32)"
            ))
        );

        let hanging_docker_cli = fake_docker_cli(
            &directory.path().join("hanging"),
            "cat > /dev/null\nexec sleep 10\n",
        )?;
        let exit_timeout = Duration::ZERO;
        assert_eq!(
            smol::block_on(DockerExecConnection::upload_file_as_remote_user(
                &hanging_docker_cli,
                &connection_options,
                &large_server,
                &remote_server,
                &executor,
                exit_timeout,
            ))
            .map_err(|error| format!("{error:#}")),
            Err(format!(
                "failed to upload {large_server:?} -> {remote_server}: {hanging_docker_cli} exec did not exit within {exit_timeout:?} after its input was closed"
            ))
        );

        let closing_docker_cli = fake_docker_cli(
            &directory.path().join("closing"),
            "exec 0<&-\nexec sleep 10\n",
        )?;
        assert_eq!(
            smol::block_on(DockerExecConnection::upload_file_as_remote_user(
                &closing_docker_cli,
                &connection_options,
                &large_server,
                &remote_server,
                &executor,
                exit_timeout,
            ))
            .map_err(|error| format!("{error:#}")),
            Err(format!(
                "failed to upload {large_server:?} -> {remote_server}: Broken pipe (os error 32)"
            ))
        );
        Ok(())
    }

    fn connection(remote_env: &[(&str, &str)]) -> DockerExecConnection {
        DockerExecConnection {
            remote_dir_for_server: "/tmp/zzz".to_string(),
            remote_binary_relpath: None,
            connection_options: DockerConnectionOptions {
                name: "container".to_string(),
                container_id: "container_id".to_string(),
                remote_user: "user".to_string(),
                upload_binary_over_docker_exec: false,
                use_podman: false,
                remote_env: remote_env
                    .iter()
                    .map(|(key, value)| (key.to_string(), value.to_string()))
                    .collect(),
            },
            remote_platform: None,
            path_style: None,
            shell: "/bin/sh".to_string(),
        }
    }

    fn redacted_docker_exec(
        connection: &DockerExecConnection,
        env: &[(&str, &str)],
        program_args: &[&str],
    ) -> String {
        let env = env
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect::<HashMap<_, _>>();
        let args = connection.docker_exec_arguments("sh", Some("/workspace"), &env, program_args);
        redact_arguments(connection.docker_cli(), "exec", &args)
    }

    #[cfg(unix)]
    fn fake_docker_cli(directory: &Path, behaviour: &str) -> Result<String> {
        std::fs::create_dir_all(directory)?;
        let docker_cli = directory.join("docker");
        std::fs::write(
            &docker_cli,
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.calls/$$\"\n{behaviour}"),
        )?;
        std::fs::create_dir_all(directory.join("docker.calls"))?;
        std::fs::set_permissions(&docker_cli, std::fs::Permissions::from_mode(0o755))?;
        Ok(docker_cli.to_string_lossy().into_owned())
    }
}
