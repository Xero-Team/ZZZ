use super::*;

#[test]
fn test_server_binary_must_print_its_version() {
    assert!(server_binary_responded(&Ok("1.2.3\n".into())));
    assert!(server_binary_responded(&Ok("0123abc\n".into())));
    assert!(!server_binary_responded(&Ok(String::new())));
    assert!(!server_binary_responded(&Ok("\n".into())));
    assert!(!server_binary_responded(&Err(anyhow!("exit status 127"))));
}

#[test]
fn test_build_command() -> Result<()> {
    let mut input_env = HashMap::default();
    input_env.insert("INPUT_VA".to_string(), "val".to_string());
    let mut env = HashMap::default();
    env.insert("SSH_VAR".to_string(), "ssh-val".to_string());

    // Test non-interactive command (interactive=false should use -T)
    let command = build_command_posix(
        Some("remote_program".to_string()),
        &["arg1".to_string(), "arg2".to_string()],
        &input_env,
        Some("~/work".to_string()),
        None,
        env.clone(),
        PathStyle::Posix,
        "/bin/bash",
        ShellKind::Posix,
        vec!["-o".to_string(), "ControlMaster=auto".to_string()],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::No,
    )?;
    assert_eq!(command.program, "ssh");
    // Should contain -T for non-interactive
    assert!(command.args.iter().any(|arg| arg == "-T"));
    assert!(!command.args.iter().any(|arg| arg == "-t"));

    // Test interactive command (interactive=true should use -t)
    let command = build_command_posix(
        Some("remote_program".to_string()),
        &["arg1".to_string(), "arg2".to_string()],
        &input_env,
        Some("~/work".to_string()),
        None,
        env.clone(),
        PathStyle::Posix,
        "/bin/fish",
        ShellKind::Fish,
        vec!["-p".to_string(), "2222".to_string()],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::Yes,
    )?;

    assert_eq!(command.program, "ssh");
    assert_eq!(
        command.args.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "-p",
            "2222",
            "-q",
            "-t",
            "-l",
            "user",
            "--",
            "host",
            "cd \"$HOME\"/work && exec env 'INPUT_VA=val' remote_program arg1 arg2"
        ]
    );
    assert_eq!(command.env, env);

    let mut input_env = HashMap::default();
    input_env.insert("INPUT_VA".to_string(), "val".to_string());
    let mut env = HashMap::default();
    env.insert("SSH_VAR".to_string(), "ssh-val".to_string());

    let command = build_command_posix(
        None,
        &[],
        &input_env,
        None,
        Some((1, "foo".to_owned(), 2)),
        env.clone(),
        PathStyle::Posix,
        "/bin/fish",
        ShellKind::Fish,
        vec!["-p".to_string(), "2222".to_string()],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::Yes,
    )?;

    assert_eq!(command.program, "ssh");
    assert_eq!(
        command.args.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "-p",
            "2222",
            "-L",
            "1:foo:2",
            "-q",
            "-t",
            "-l",
            "user",
            "--",
            "host",
            "cd && exec env 'INPUT_VA=val' /bin/fish -l"
        ]
    );
    assert_eq!(command.env, env);

    Ok(())
}

#[test]
fn test_build_command_windows() -> Result<()> {
    use base64::Engine as _;

    let encode_utf16_base64 = |script: &str| {
        let utf16_bytes: Vec<u16> = script.encode_utf16().collect();
        let byte_slice: Vec<u8> = utf16_bytes.iter().flat_map(|&u| u.to_le_bytes()).collect();
        base64::engine::general_purpose::STANDARD.encode(&byte_slice)
    };

    let mut input_env = HashMap::default();
    input_env.insert("INPUT_VAR".to_string(), "val".to_string());
    let mut env = HashMap::default();
    env.insert("SSH_VAR".to_string(), "ssh-val".to_string());

    // Non-interactive command (Interactive::No should use -T and keep the command unquoted,
    // because Windows OpenSSH already quotes the command in non-PTY mode)
    let command = build_command_windows(
        Some("remote_program".to_string()),
        &["arg1".to_string(), "arg2".to_string()],
        &input_env,
        Some(r"C:\work".to_string()),
        None,
        env.clone(),
        PathStyle::Windows,
        "nu.exe",
        ShellKind::Nushell,
        vec!["-p".to_string(), "2222".to_string()],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::No,
    )?;

    let expected_non_interactive_exec = format!(
        "powershell.exe -E {}",
        encode_utf16_base64(r"Set-Location -Path C:\work ; &remote_program arg1 arg2")
    );
    assert_eq!(command.program, "ssh");
    assert_eq!(
        command.args.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "-p",
            "2222",
            "-q",
            "-T",
            "-l",
            "user",
            "--",
            "host",
            &expected_non_interactive_exec,
        ]
    );
    assert_eq!(command.env, env);

    // Interactive command (Interactive::Yes should use -t and wrap the command in quotes,
    // because Windows OpenSSH concatenates the command unquoted in PTY mode)
    let command = build_command_windows(
        None,
        &[],
        &input_env,
        Some(r"D:\code\test_python".to_string()),
        Some((1, "foo".to_owned(), 2)),
        env.clone(),
        PathStyle::Windows,
        "nu.exe",
        ShellKind::Nushell,
        vec!["-p".to_string(), "2222".to_string()],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::Yes,
    )?;

    let expected_interactive_exec = format!(
        "\"powershell.exe -E {}\"",
        encode_utf16_base64(r"Set-Location -Path D:\code\test_python ; nu.exe")
    );
    assert_eq!(command.program, "ssh");
    assert_eq!(
        command.args.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "-p",
            "2222",
            "-L",
            "1:foo:2",
            "-q",
            "-t",
            "-l",
            "user",
            "--",
            "host",
            &expected_interactive_exec,
        ]
    );
    assert_eq!(command.env, env);

    Ok(())
}

#[test]
fn test_build_command_quotes_env_assignment() -> Result<()> {
    let mut input_env = HashMap::default();
    input_env.insert("ZZZ$(echo foo)".to_string(), "value".to_string());

    let command = build_command_posix(
        Some("remote_program".to_string()),
        &[],
        &input_env,
        None,
        None,
        HashMap::default(),
        PathStyle::Posix,
        "/bin/bash",
        ShellKind::Posix,
        vec![],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::No,
    )?;

    let remote_command = command
        .args
        .last()
        .context("missing remote command argument")?;
    assert!(
        remote_command.contains("exec env 'ZZZ$(echo foo)=value' remote_program"),
        "expected env assignment to be quoted, got: {remote_command}"
    );

    Ok(())
}

#[test]
fn test_sftp_put_command_quotes_paths() {
    assert_eq!(
        sftp_put_command(
            "/tmp/ZZZ Repro/remote_server",
            ".zzz_server/downloaded server",
        ),
        "put \"/tmp/ZZZ Repro/remote_server\" \".zzz_server/downloaded server\"\n"
    );
}

#[test]
fn test_sftp_put_command_escapes_quotes_in_paths() {
    assert_eq!(
        sftp_put_command(
            r#"/tmp/ZZZ "Nightly"/remote_server"#,
            ".zzz_server/remote_server",
        ),
        "put \"/tmp/ZZZ \\\"Nightly\\\"/remote_server\" \".zzz_server/remote_server\"\n"
    );
}

#[test]
fn test_sftp_put_command_doubles_trailing_destination_backslash_before_closing_quote() {
    assert_eq!(
        sftp_put_command("/tmp/remote_server", r"C:\zzz server\"),
        "put \"/tmp/remote_server\" \"C:\\\\zzz server\\\\\"\n"
    );
}

#[test]
fn test_sftp_put_command_doubles_source_backslashes_for_posix_glob() {
    assert_eq!(
        sftp_put_command(
            r"/tmp/zzz\server/remote_server",
            ".zzz_server/remote_server",
        ),
        "put \"/tmp/zzz\\\\server/remote_server\" \".zzz_server/remote_server\"\n"
    );
}

#[test]
fn test_sftp_put_command_doubles_windows_source_backslashes_on_all_platforms() {
    assert_eq!(
        sftp_put_command(
            r"C:\Users\Smit\ZZZ Repro\remote_server",
            ".zzz_server/remote_server",
        ),
        "put \"C:\\\\Users\\\\Smit\\\\ZZZ Repro\\\\remote_server\" \".zzz_server/remote_server\"\n"
    );
}

#[test]
fn scp_args_exclude_port_forward_flags() {
    let options = SshConnectionOptions {
        host: "example.com".into(),
        args: Some(vec![
            "-p".to_string(),
            "2222".to_string(),
            "-o".to_string(),
            "StrictHostKeyChecking=no".to_string(),
        ]),
        port_forwards: Some(vec![SshPortForwardOption {
            local_host: Some("127.0.0.1".to_string()),
            local_port: 8080,
            remote_host: Some("127.0.0.1".to_string()),
            remote_port: 80,
        }]),
        ..Default::default()
    };

    let ssh_args = options.additional_args();
    assert!(
        ssh_args.iter().any(|arg| arg.starts_with("-L")),
        "expected ssh args to include port-forward: {ssh_args:?}"
    );

    let scp_args = options.additional_args_for_scp();
    assert_eq!(
        scp_args,
        vec![
            "-p".to_string(),
            "2222".to_string(),
            "-o".to_string(),
            "StrictHostKeyChecking=no".to_string(),
        ]
    );
}

#[test]
fn test_host_parsing() -> Result<()> {
    let opts = SshConnectionOptions::parse_command_line("user@2001:db8::1")?;
    assert_eq!(opts.host, "2001:db8::1".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, None);

    let opts = SshConnectionOptions::parse_command_line("user@[2001:db8::1]:2222")?;
    assert_eq!(opts.host, "2001:db8::1".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, Some(2222));

    let opts = SshConnectionOptions::parse_command_line("user@[2001:db8::1]")?;
    assert_eq!(opts.host, "2001:db8::1".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, None);

    let opts = SshConnectionOptions::parse_command_line("2001:db8::1")?;
    assert_eq!(opts.host, "2001:db8::1".into());
    assert_eq!(opts.username, None);
    assert_eq!(opts.port, None);

    let opts = SshConnectionOptions::parse_command_line("[2001:db8::1]:2222")?;
    assert_eq!(opts.host, "2001:db8::1".into());
    assert_eq!(opts.username, None);
    assert_eq!(opts.port, Some(2222));

    let opts = SshConnectionOptions::parse_command_line("user@example.com:2222")?;
    assert_eq!(opts.host, "example.com".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, Some(2222));

    let opts = SshConnectionOptions::parse_command_line("user@192.168.1.1:2222")?;
    assert_eq!(opts.host, "192.168.1.1".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, Some(2222));

    Ok(())
}

#[test]
fn test_parse_command_line_with_ssh_executable() -> Result<()> {
    let opts = SshConnectionOptions::parse_command_line("ssh -p 2222 user@example.com")?;
    assert_eq!(opts.host, "example.com".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, Some(2222));

    let opts = SshConnectionOptions::parse_command_line(
        "'ssh' '-i' '/Users/test/Library/Application Support/key' '-p' '64042' '-o' 'ControlMaster=auto' 'user@127.0.0.1'",
    )?;
    assert_eq!(opts.host, "127.0.0.1".into());
    assert_eq!(opts.username, Some("user".to_string()));
    assert_eq!(opts.port, Some(64042));
    assert_eq!(
        opts.args,
        Some(vec![
            "-i".to_string(),
            "/Users/test/Library/Application Support/key".to_string(),
            "-o".to_string(),
            "ControlMaster=auto".to_string(),
        ])
    );

    let opts = SshConnectionOptions::parse_command_line("\"ssh\" user@example.com")?;
    assert_eq!(opts.host, "example.com".into());
    assert_eq!(opts.username, Some("user".to_string()));

    // A bare `ssh` is a hostname, not the executable.
    let opts = SshConnectionOptions::parse_command_line("ssh")?;
    assert_eq!(opts.host, "ssh".into());
    assert_eq!(opts.username, None);

    let opts = SshConnectionOptions::parse_command_line("ssh user@ssh")?;
    assert_eq!(opts.host, "ssh".into());
    assert_eq!(opts.username, Some("user".to_string()));

    Ok(())
}

#[test]
fn test_parse_port_forward_spec_ipv6() -> Result<()> {
    let pf = parse_port_forward_spec("[::1]:8080:[::1]:80")?;
    assert_eq!(pf.local_host, Some("::1".to_string()));
    assert_eq!(pf.local_port, 8080);
    assert_eq!(pf.remote_host, Some("::1".to_string()));
    assert_eq!(pf.remote_port, 80);

    let pf = parse_port_forward_spec("8080:[::1]:80")?;
    assert_eq!(pf.local_host, None);
    assert_eq!(pf.local_port, 8080);
    assert_eq!(pf.remote_host, Some("::1".to_string()));
    assert_eq!(pf.remote_port, 80);

    let pf = parse_port_forward_spec("[2001:db8::1]:3000:[fe80::1]:4000")?;
    assert_eq!(pf.local_host, Some("2001:db8::1".to_string()));
    assert_eq!(pf.local_port, 3000);
    assert_eq!(pf.remote_host, Some("fe80::1".to_string()));
    assert_eq!(pf.remote_port, 4000);

    let pf = parse_port_forward_spec("127.0.0.1:8080:localhost:80")?;
    assert_eq!(pf.local_host, Some("127.0.0.1".to_string()));
    assert_eq!(pf.local_port, 8080);
    assert_eq!(pf.remote_host, Some("localhost".to_string()));
    assert_eq!(pf.remote_port, 80);

    Ok(())
}

#[test]
fn test_port_forward_ipv6_formatting() {
    let options = SshConnectionOptions {
        host: "example.com".into(),
        port_forwards: Some(vec![SshPortForwardOption {
            local_host: Some("::1".to_string()),
            local_port: 8080,
            remote_host: Some("::1".to_string()),
            remote_port: 80,
        }]),
        ..Default::default()
    };

    let args = options.additional_args();
    assert!(
        args.iter().any(|arg| arg == "-L[::1]:8080:[::1]:80"),
        "expected bracketed IPv6 in -L flag: {args:?}"
    );
}

#[test]
fn test_build_command_with_ipv6_port_forward() -> Result<()> {
    let command = build_command_posix(
        None,
        &[],
        &HashMap::default(),
        None,
        Some((8080, "::1".to_owned(), 80)),
        HashMap::default(),
        PathStyle::Posix,
        "/bin/bash",
        ShellKind::Posix,
        vec![],
        vec![
            "-l".to_string(),
            "user".to_string(),
            "--".to_string(),
            "host".to_string(),
        ],
        Interactive::No,
    )?;

    assert!(
        command.args.iter().any(|arg| arg == "8080:[::1]:80"),
        "expected bracketed IPv6 in port forward arg: {:?}",
        command.args
    );

    Ok(())
}

#[test]
fn test_ssh_destination_args_pass_username_verbatim() {
    let args_for = |username: &str| {
        SshConnectionOptions {
            host: "192.168.1.50".into(),
            username: Some(username.to_string()),
            ..Default::default()
        }
        .ssh_destination_args()
    };

    assert_eq!(
        args_for(r"DOMAIN\user"),
        ["-l", r"DOMAIN\user", "--", "192.168.1.50"]
    );
    assert_eq!(
        args_for("DOMAIN/user"),
        ["-l", "DOMAIN/user", "--", "192.168.1.50"]
    );
    assert_eq!(
        args_for("user@jumphost"),
        ["-l", "user@jumphost", "--", "192.168.1.50"]
    );
    assert_eq!(
        args_for("-oProxyCommand=touch /tmp/pwned"),
        [
            "-l",
            "-oProxyCommand=touch /tmp/pwned",
            "--",
            "192.168.1.50"
        ]
    );

    let options = SshConnectionOptions {
        host: "-oProxyCommand=touch /tmp/pwned".into(),
        ..Default::default()
    };
    assert_eq!(
        options.ssh_destination_args(),
        ["--", "-oProxyCommand=touch /tmp/pwned"]
    );
}

#[test]
fn test_debug_redacts_password() {
    let options = SshConnectionOptions {
        host: "example.com".into(),
        username: Some("user".to_string()),
        password: Some("hunter2".to_string()),
        ..Default::default()
    };

    let debug = format!("{options:?}");
    assert!(
        !debug.contains("hunter2"),
        "debug output rendered the password: {debug}"
    );
    assert!(debug.contains("<redacted>"), "debug output: {debug}");

    let without_password = SshConnectionOptions {
        password: None,
        ..options
    };
    let debug = format!("{without_password:?}");
    assert!(!debug.contains("redacted"), "debug output: {debug}");
}

#[test]
fn test_serialization_omits_password() {
    let options = SshConnectionOptions {
        host: "example.com".into(),
        username: Some("user".to_string()),
        password: Some("hunter2".to_string()),
        ..Default::default()
    };

    let serialized = serde_json::to_string(&options).expect("serializing ssh options");
    assert!(
        !serialized.contains("hunter2") && !serialized.contains("password"),
        "serialized options carry the password: {serialized}"
    );

    let restored: SshConnectionOptions =
        serde_json::from_str(&serialized).expect("deserializing ssh options");
    assert_eq!(restored.password, None);
    assert_eq!(restored.host, options.host);
}
