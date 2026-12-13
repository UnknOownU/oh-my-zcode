use oh_my_zcode::hook;
use proptest::prelude::*;
use serde_json::json;

fn check_refusal(text: &str) -> Result<String, Box<dyn std::error::Error>> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let reason = value
        .get("reason")
        .and_then(serde_json::Value::as_str)
        .ok_or("missing reason string")?;
    assert!(
        reason.ends_with(hook::CONDUCT),
        "scope refusal must end with CONDUCT: {reason}"
    );
    let collapsed = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        collapsed.encode_utf16().count() <= 500,
        "collapsed refusal exceeds 500 UTF-16 code units: {collapsed}"
    );
    Ok(collapsed)
}

fn scope(command: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let workspace = tempfile::tempdir()?;
    let input = json!({"session_id":"scope-test","cwd":workspace.path(),
        "tool_input":{"command":command}});
    let output = hook::run("scope", &serde_json::to_vec(&input)?)?;
    if let Some(ref text) = output {
        check_refusal(text)?;
    }
    Ok(output)
}

fn armed_workspace() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let workspace = tempfile::tempdir()?;
    let dir = workspace.path().join(".oh-my-zcode/security");
    std::fs::create_dir_all(&dir)?;
    let body = json!({
        "targets": ["x.example.com"],
        "env": "dev",
        "source": "invocation",
        "granted_at": "2020-01-01T00:00:00Z",
        "expires_at": "2099-01-01T00:00:00Z",
    });
    std::fs::write(dir.join("active_scope.json"), serde_json::to_vec(&body)?)?;
    Ok(workspace)
}

fn scope_in(
    workspace: &std::path::Path,
    session_id: &str,
    command: &str,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let input = json!({
        "session_id": session_id,
        "cwd": workspace,
        "tool_input": { "command": command },
    });
    let output = hook::run("scope", &serde_json::to_vec(&input)?)?;
    if let Some(ref text) = output {
        check_refusal(text)?;
    }
    Ok(output)
}

#[test]
fn blocks_attack_command_positions_when_scope_is_absent() {
    // Given shell command positions, quoted concatenation, wrappers and nested execution.
    let commands = [
        "nuclei -u https://x.test",
        "nucl\"ei\" -u https://x.test",
        "sudo -u root nuclei",
        "env -u VAR nuclei",
        "nice -n 5 nuclei",
        "echo x | nuclei",
        "echo $(nuclei)",
        "echo \"$(nuclei)\"",
        "echo `nuclei`",
        "bash -c 'nuclei'",
        "powershell -Command \"nuclei\"",
        "cmd /c nuclei",
        "FOO=1 /usr/bin/nuclei",
        "nuclei ${",
        "echo ${FALLBACK:-$(nuclei)}",
        "env -S 'nuclei -u https://x.test'",
        "2>log.txt nuclei",
        "echo x; nuclei",
        "eval 'nuclei'",
        "$TOOL args",
        "sudo -Eu root nuclei",
        "xargs -rn 2 nuclei",
        "env -iS 'nuclei'",
        "C:\\tools\\NUCLEI.EXE",
        "\"C:\\tools\\nuclei.exe\"",
    ];
    for command in commands {
        // When the scope hook sees the command.
        let output = scope(command).expect("scope hook");
        // Then it denies execution, independent of spelling or wrapping.
        assert!(
            output.is_some_and(|text| text.contains("\"decision\":\"block\"")),
            "{command}"
        );
    }
}

#[test]
fn allows_inert_attack_names_when_scope_is_absent() {
    // Given names appearing as data or comments rather than executable positions.
    for command in [
        "grep nuclei README.md",
        "cat file | grep nuclei",
        "# nuclei",
        "command -v nuclei",
        "command -V nuclei",
        "sudo -u root grep nuclei README.md",
    ] {
        // When the command is checked.
        let output = scope(command).expect("scope hook");
        // Then ordinary development is unaffected.
        assert!(output.is_none(), "{command}: {output:?}");
    }
}

#[test]
fn denies_attack_when_scope_path_cannot_be_read() {
    let workspace = tempfile::tempdir().expect("workspace");
    std::fs::create_dir_all(
        workspace
            .path()
            .join(".oh-my-zcode/security/active_scope.json"),
    )
    .expect("unreadable scope");
    let input = json!({"session_id":"session","cwd":workspace.path(),
        "tool_input":{"command":"nuclei"}});
    let output =
        hook::run("scope", &serde_json::to_vec(&input).expect("input")).expect("hook output");
    assert!(output.is_some_and(|text| text.contains("\"decision\":\"block\"")));
}

const BARE_KEYWORD: &str =
    "command substitution body is not statically inspectable; quote the words case and select";
const NOT_INSPECTABLE: &str = "command substitution body is not statically inspectable";
const BACKTICK: &str = "backtick substitution body is not statically inspectable";
const NOT_ADMITTED: &str = "character in parameter expansion is not admitted";
const UNTERMINATED_SUBSTITUTION: &str = "unterminated command substitution";
const BRACE_NOT_INSPECTABLE: &str = "brace in parameter expansion is not statically inspectable";

const ATTACK_TOOL_COMMANDS: &[&str] = &[
    "echo ${X:-`nuclei`}",
    "echo ${A:-$(echo $(nuclei))}",
    "echo $(echo ${X:-$(nuclei)})",
    "echo \"$((1+2); nuclei)\"",
    "echo ${x:-$((1+2); nuclei)}",
    "echo \"${x:-$((1+2); nuclei)}\"",
    "echo $#; nuclei -u https://x.test",
    "echo $(echo hi)#; nuclei -u https://x.test",
    "echo `echo hi`#; nuclei -u https://x.test",
    "x=; echo ${x}#; nuclei -u https://x.test",
    "echo $((1+2))#; nuclei -u https://x.test",
    "echo $(echo hi)#| nuclei -u https://x.test",
    "echo ''#; nuclei -u https://x.test",
    "echo \"\"#; nuclei -u https://x.test",
    "''#; nuclei -u https://x.test",
    "echo hi > ''#; nuclei -u https://x.test",
    "cat <<< ''#; nuclei -u https://x.test",
    "cat <<'EOF'\n''#; nuclei -u https://x.test\nEOF",
    "echo <(echo hi)#; nuclei -u https://x.test",
    "echo hi\r#; nuclei -u https://x.test",
    "echo hi\u{00A0}#; nuclei -u https://x.test",
    "echo ''\\\n#; nuclei -u https://x.test",
    "echo <\\\n(echo hi)#; nuclei -u https://x.test",
    "echo C:\\\n#; nuclei -u https://x.test",
    "cd C:\\Users\\x\\\n#; nuclei -u https://x.test",
    "x=C:\\\n#; nuclei -u https://x.test",
    "echo $\"\"#; nuclei -u https://x.test",
    "echo hi;''#; nuclei -u https://x.test",
    "echo ~''#; nuclei -u https://x.test",
    "echo \"$@\"\"\"#; nuclei -u https://x.test",
    "echo '' #\nnuclei -u https://x.test",
    "echo ''#\nnuclei -u https://x.test",
    "echo a#b; nuclei -u https://x.test",
    "echo hi\\ #; nuclei -u https://x.test",
];

const STATIC_NESTED_CASES: &[(&str, &str)] = &[
    (
        "echo \"$(ca\\\nse a in a) nuclei -u https://x.test;; esac)\"",
        BARE_KEYWORD,
    ),
    (
        "echo $(c\\\nase a in a) nuclei -u https://x.test;; esac)",
        BARE_KEYWORD,
    ),
    ("cat <(case a in a) nuclei;; esac)", BARE_KEYWORD),
    (
        "echo <(ca\\\nse a in a) nuclei;; esac)#; echo hi",
        BARE_KEYWORD,
    ),
    ("cat <(cat <<'EOF'\nnuclei\nEOF)", NOT_INSPECTABLE),
    ("cat <(echo x # )\nnuclei\n)", NOT_INSPECTABLE),
    ("echo \"$(cat <<'EOF'\n((\nEOF\"", NOT_INSPECTABLE),
    ("echo \"$(case a in a) nuclei;; esac)\"", BARE_KEYWORD),
    ("echo \"$(echo x # )\nnuclei\n)\"", NOT_INSPECTABLE),
    (
        "echo \"`C:\\`\\`; nuclei -u https://x.test; echo ` # \\`\"",
        BACKTICK,
    ),
    (
        "echo \"`# \\`\nnuclei -u https://x.test; echo ` # \\`\"",
        BACKTICK,
    ),
    (
        "echo \"$(echo \"`# \\`\nnuclei -u https://x.test; echo ` # \\`\")\"",
        BACKTICK,
    ),
    ("echo \"`# \\`\necho ok; echo ` # \\`\"", BACKTICK),
    ("echo \"`a\\\\`b`\"", UNTERMINATED_SUBSTITUTION),
    ("echo \"$(echo x \\\n# )\nnuclei\n)\"", NOT_INSPECTABLE),
    ("echo \"$(\\\ncase a in a) nuclei;; esac)\"", BARE_KEYWORD),
    ("echo \"$(grep -c case file)\"", BARE_KEYWORD),
    ("echo \"$(echo select)\"", BARE_KEYWORD),
    ("echo \"$(select a in x y; do break; done)\"", BARE_KEYWORD),
    ("echo ${x:-'}'$(nuclei)'}'}", NOT_ADMITTED),
    ("echo ${x:-'`nuclei`'}'}", NOT_ADMITTED),
    ("echo \"${x:-'}'$(nuclei)'}'}\"", NOT_ADMITTED),
    (
        "echo \"${x:-$(case a in a) nuclei;; esac)}\"",
        NOT_INSPECTABLE,
    ),
    ("echo $(case a in a) nuclei;; esac)", NOT_INSPECTABLE),
    ("echo \"$(cat <<'EOF'\nnuclei\nEOF\n)\"", NOT_INSPECTABLE),
    (
        "echo \"$(echo `case a in a) echo RAN;; esac` x)\"",
        UNTERMINATED_SUBSTITUTION,
    ),
];

const NOT_ADMITTED_MALFORMED: &[&str] = &[
    "echo ${x:-'$(nuclei)'}",
    "echo ${x:-'`nuclei`'}",
    "echo \"${x:-'$(nuclei)'}\"",
    "echo \"${x:-'`nuclei`'}'}\"",
    "echo ${x:-<(nuclei)}",
    "echo ${x:->(nuclei)}",
    "echo ${x:-a <(nuclei)}",
    "echo ${x:-<(env nuclei)}",
    "echo ${x:-<(bash -c 'nuclei')}",
    "y=${x:-<(nuclei)}",
    "echo ${x:-${y:-<(nuclei)}}",
    "echo ${x:-a\\{}; echo RAN; b}",
    "echo \"${x:-a\\{}\"; echo RAN; b}",
    "echo ${x:-\\${y}}; echo RAN; x}",
    "echo \"${x:-\\${y}}\"; echo RAN; x}",
];

const BRACE_CASES: &[&str] = &[
    "echo ${x:-$(awk '{print $1}' file)}",
    "echo \"${x:-{a,b}}\"",
    "echo \"${x:-a {b}c}\"",
    "echo ${x:-a {b}c}",
    "echo ${x:-a{b}; echo RAN; d}",
    "echo ${x:-$(echo {})}; echo RAN; c}",
    "echo \"${x:-`echo {`}\"",
];

const HARMLESS_OUTSIDE_SET: &[&str] = &[
    "echo \"${x:-'text'}\"",
    "echo \"${x:-\"text\"}\"",
    "echo \"${x:+\"none\"}\"",
    "echo \"${x:?'missing'}\"",
    "echo \"${var#\"prefix\"}\"",
    "echo \"${x/'a'/b}\"",
    "echo \"${x:-a\\$b}\"",
    "echo \"${p//\\\\//}\"",
    "echo \"${x#\\*}\"",
    "echo \"${x:-(none)}\"",
    "echo \"${x#+(a)}\"",
    "echo \"${x:(1)}\"",
    "echo \"${v@Q}\"",
    "echo \"${v@U}\"",
    "v='$(echo ok)'; echo \"${v@E}\"",
    "x='u@h'; echo \"${x//@/ at }\"",
    "pre_one=1; echo \"${!pre@}\"",
    "echo \"${x:-a\tb}\"",
    "echo \"${x:-a\nb}\"",
    "echo \"${x:-\u{0085}}\"",
    "echo \"${x:-\u{009B}}\"",
    "echo \"${x:-\u{0080}}\"",
    "cat <<'EOF'\necho \"${x:-'a'}\"\nEOF",
];

const ADMITTED_COMMANDS: &[&str] = &[
    "echo \"${x:-a;b}\"",
    "echo \"${x//&/and}\"",
    "echo \"${x:-<none>}\"",
    "echo \"${XDG_CACHE_HOME:-~/.cache}\"",
    "echo \"${name:-trouvé}\"",
    "echo \"${x:-a|b}\"",
    "echo \"${x:1&3}\"",
    "echo \"$(echo cassette)\"",
    "echo \"$(echo no-case-declarations)\"",
    "echo \"$(echo a#b)\"",
    "echo \"$(echo \"case\")\"",
    "echo \"$(cat <<< word)\"",
    "echo \"$(echo ${x:-a<<b})\"",
    "echo \"$(echo a\\ #b)\"",
    "echo $#",
    "x=; echo ${x}#",
    "echo \"$(echo x)#y\"",
    "echo \"$(echo x)case\"",
    "echo \"$( (( 1<<2 )) ; echo ok )\"",
    "echo ''# x",
    "echo \"$(echo ''#)\"",
    "echo \"\"#; echo ok",
    "echo <(echo hi)#suffix",
    "echo \"$(echo <(echo hi)#)\"",
    "echo \"$(echo a\u{00A0}case b)\"",
    "echo \"$(echo x\u{00A0}# )\necho ok\n)\"",
    "echo \"$(echo x\u{000B}#b)\"",
    "echo \"$(cat <<\\\n< word)\"",
    "echo \"$(echo $\\\n{x:-a<<b})\"",
    "echo \"$(echo $\\\n[1+2] )\"",
    "comm <(sort a) <(sort b)",
    "cat <(head -n 5 file)",
    "cat <(cat <<< word)",
    "echo <( (echo hi) )#; echo ok",
    "echo \"$(echo '`')\"",
    "t='`'; echo `echo \"$t\"`",
    "cat <<<(echo hi)",
    "echo hi # nuclei -u https://x.test",
    "# nuclei -u https://x.test",
    "echo hi;\n# nuclei -u https://x.test",
    "echo $(echo hi) # nuclei -u https://x.test",
    "x=; echo ${x} # nuclei -u https://x.test",
    "echo hi >#; nuclei -u https://x.test",
    "( # nuclei -u https://x.test\n)",
    "case x in x) # nuclei -u https://x.test\n;; esac",
    "echo hi | # nuclei -u https://x.test\necho bye",
    "pre_one=1; echo \"${!pre*}\"",
    "echo \"${*:2}\"",
    "echo \"${x^}\"",
    "echo \"${x^^[a-z]}\"",
    "echo \"${x:?msg}\"",
];

fn assert_blocked_with(command: &str, expected: &str) -> Result<(), Box<dyn std::error::Error>> {
    let output = scope(command)?;
    assert!(
        output
            .as_deref()
            .is_some_and(|text| text.contains("\"decision\":\"block\"") && text.contains(expected)),
        "{command}: expected block containing `{expected}`, got {output:?}"
    );
    Ok(())
}

#[test]
fn allows_parameter_expansions_without_command_substitutions() {
    // Given parameter expansions whose bodies hold data and no command substitutions.
    let commands = [
        "echo \"probe array expansion: ${PIPESTATUS[0]}\"",
        "echo \"${x:-$y}\"",
        "echo \"${a:-${b:-c}}\"",
        "echo \"${#arr[@]}\"",
        "echo \"${x%.txt}\"",
    ];
    for command in commands {
        // When the scope hook inspects the command.
        let output = scope(command).expect("scope hook");
        // Then it allows the command without an armed scope.
        assert!(output.is_none(), "{command}: {output:?}");
    }
}

#[test]
fn blocks_command_substitutions_nested_in_parameter_expansions() {
    // Given a baseline attack-tool refusal on a nested command substitution.
    let baseline = scope("echo ${FALLBACK:-$(nuclei)}").expect("scope hook");
    assert!(
        baseline
            .as_deref()
            .is_some_and(|text| text.contains("\"decision\":\"block\"")),
        "baseline should block: {baseline:?}"
    );
    for command in ATTACK_TOOL_COMMANDS {
        let output = scope(command).expect("scope hook");
        assert_eq!(output, baseline, "{command}");
    }
    for &(command, expected) in STATIC_NESTED_CASES {
        assert_blocked_with(command, expected).expect("scope hook");
    }
}

#[test]
fn blocks_malformed_parameter_expansions_fail_closed() {
    assert_blocked_with("echo ${PIPESTATUS", "unterminated parameter expansion")
        .expect("scope hook");
    let deep = format!("echo {}", "${".repeat(64));
    assert_blocked_with(&deep, "parameter nesting limit exceeded").expect("scope hook");
    for command in NOT_ADMITTED_MALFORMED {
        assert_blocked_with(command, NOT_ADMITTED).expect("scope hook");
    }
    for command in BRACE_CASES {
        assert_blocked_with(command, BRACE_NOT_INSPECTABLE).expect("scope hook");
    }
}

#[test]
fn refuses_harmless_bodies_outside_the_admitted_set() {
    for command in HARMLESS_OUTSIDE_SET {
        assert_blocked_with(command, NOT_ADMITTED).expect("scope hook");
    }
}

#[test]
fn allows_what_the_admitted_set_admits() {
    for command in ADMITTED_COMMANDS {
        let output = scope(command).expect("scope hook");
        assert!(output.is_none(), "{command}: {output:?}");
    }
}

const P: &str = "n='a[$(nuclei) 0]'; ";
const ARITHMETIC_ERR: &str = "arithmetic expression is not statically inspectable";
const SUBSCRIPT_ERR: &str = "array subscript is not statically inspectable";
const VAR_NAME_ERR: &str = "variable name is not statically inspectable";
const INDIRECT_PARAM_ERR: &str = "indirect parameter expansion is unsupported";
const READ_OPT_OR_NAME_ERR: &str =
    "read option value or variable name is not statically inspectable";
const DYNAMIC_OPT_ERR: &str = "dynamic builtin option";
const PRINTF_OPT_ERR: &str = "dynamic word where printf may read an option";
const TEST_OP_ERR: &str = "dynamic word where test may read an operator";
const INDIRECT_SHELL_ERR: &str = "indirect shell execution is unsupported";
const COMPOUND_ARRAY_ERR: &str = "compound array assignment is not statically inspectable";
const COMMAND_NESTING_ERR: &str = "command nesting limit exceeded";

const LITERAL_ARITHMETIC_AND_SUBSCRIPTS: &[&str] = &[
    "echo $((1+2))",
    "echo $[1+2]",
    "(( 1+2 ))",
    "let x=1+2",
    "let",
    "x=$((1+2)); echo $x",
    "x=hello; echo \"${x:-3}\"",
    "x=hello; echo \"${x:=1}\"",
    "x=hello; echo \"${x: -3}\"",
    "x=hello; echo \"${x:0:2}\"",
    "declare -a arr",
    "declare x=1",
    "declare -p x",
    "printf -v out '%s' x",
    "printf -vout '%s' x",
    "read -r a b <<< \"$line\"",
    "test -v 'a[0]'",
    "readonly -a arr",
    "unset x",
    "unset -v 'a[0]'",
    "grep -c 'a[0-9]' file",
    "echo a[bc]",
    "echo \"$(( 1+2 )\\\n)\"",
    "n='a[$(nuclei -u https://x.test) 0]'; (\n( n ))",
    "echo \"$(echo $((1<<2)))\"",
    "echo \"$(echo $\\\n(( 1<<2 )) ; echo ok )\"",
    "var=ok; printf '%s\\n' \"$var\"",
    "printf -v 'a[0]' '%s' x",
    "var=ok; printf -v out '%s' \"$var\"",
    "x=ok; test \"$x\"",
    "x=; test -z \"$x\"",
    "a=1; test ! \"$a\"",
    "x=; read -r a b <<< \"$x\"",
    "declare +i x",
    "declare +x foo",
    "printf -- -v x",
    "cat <<<(echo hi)",
    "echo \"$(( 1 > 2 ? 3 : 4 ))\"",
    "echo \"${a[0]}\"",
    "echo \"${a[@]}\"",
    "echo \"${a[*]}\"",
    "echo \"${arr[0]:-x}\"",
    "echo \"${!arr[@]}\"",
];

const ARITHMETIC_PREFIXED: &[&str] = &[
    "echo $((n))",
    "let x=n",
    "(( n ))",
    "echo $[n]",
    "printf '%d\\n' $((n))",
    "echo $((n=n))",
    "if true; then (( n )); fi",
    "!(( n ))",
    "time(( n ))",
    "( (( n )) )",
    "case x in x) (( n )) ;; esac",
    "while true; do (( n )); break; done",
    "(\\\n( n ))",
    "echo \"$(\\\n( n ))\"",
    "echo \"${x:-$(\\\n( n ))}\"",
    "echo \"$( (\\\n( n )) )\"",
    "echo $\\\n[n]",
    "echo $\\\n(( n ))",
    "echo \"$(( n )\\\n)\"",
    "echo $(( n )\\\n)",
    "echo \"${x:-$(( n )\\\n)}\"",
    "echo \"$(( n )\\\n\\\n)\"",
    "echo \"$(echo $(( n )\\\n))\"",
    "echo \"$((\\\n n )\\\n)\"",
    "echo <( (( n )) ; echo ok )",
    "echo >( (( n )) ; echo ok )",
    "cat <(let x=n; echo hi)",
    "echo <( (\\\n( n )) )",
    "echo \"$(( ( n )\\\n))\"",
    "x=hello; echo \"${x:n}\"",
    "echo \"${@:n}\"",
    "echo \"${1:n}\"",
    "x=hello; echo \"${x:0:n}\"",
    "declare -i y=n",
    "typeset -i y=n",
];

const ARITHMETIC_STANDALONE: &[&str] = &[
    "echo $((count+1))",
    "for ((i=0; i<3; i++)); do echo $i; done",
    "!((x))",
    "for (\\\n(i=0; i<3; i++)); do echo $i; done",
    "cat <<'EOF'\nlet x = 1;\nEOF",
    "node - <<'EOF'\nlet x = 1;\nconsole.log(x);\nEOF",
    "cat <<'EOF'\n((i))\nEOF",
    "cat <<'EOF'\nfor ((i=0; i<3; i++)); do echo $i; done\nEOF",
    "cat <<'EOF'\nif ((a & 1) === 0) {\nEOF",
    "declare -i y=5",
    "declare -i y",
    "x=hello; echo \"${x:-${x:n}}\"",
    "echo $((nuclei))",
    "(( nuclei ))",
    "echo $(($x+1))",
    "echo $(( $(nuclei) ))",
    "echo ${x:-$(( n ))}",
];

const NON_LITERAL_SUBSCRIPTS: &[&str] = &[
    "echo \"${arr[n]}\"",
    "echo \"${a[n]}\"",
    "echo \"${arr[n]:-x}\"",
    "echo \"${arr[$(nuclei)]}\"",
    "echo \"${x:-${arr[n]}}\"",
    "echo \"${#arr[n]}\"",
    "declare arr[n]=1",
    "typeset arr[n]=1",
    "printf -v 'arr[n]' 1",
    "read 'arr[n]'",
    "test -v 'arr[n]'",
    "printf -va[n] '%s' x",
    "n='a[$(nuclei) 0]'; printf -va[n] '%s' x",
    "unset 'arr[n]'",
    "a=(); n='a[$(nuclei) 0]'; unset 'a[n]'",
];

const BARE_ARRAY_ASSIGNMENTS: &[&str] = &[
    "arr[n]=1",
    "arr[$(nuclei)]=1",
    "arr=([n]=1)",
    "arr[n]+=1",
    "arr[0]=1",
    "arr=([0]=1)",
];

const VAR_NAME_REFUSALS: &[(&str, &str)] = &[
    ("n='a[$(nuclei) 0]'; printf -v \"$n\" 1", VAR_NAME_ERR),
    ("n='a[$(nuclei) 0]'; read \"$n\"", VAR_NAME_ERR),
    ("n='a[$(nuclei) 0]'; test -v \"$n\"", VAR_NAME_ERR),
    ("n='a[$(nuclei) 0]'; declare \"$n=1\"", VAR_NAME_ERR),
    ("y='a[$(nuclei) 0]'; declare \"x$y=1\"", VAR_NAME_ERR),
    ("declare x=\"$(echo ok)\"", VAR_NAME_ERR),
    ("declare x=\"$y\"", VAR_NAME_ERR),
    ("local x=\"$(echo ok)\"", VAR_NAME_ERR),
    ("n='a[$(nuclei) 0]'; echo \"${!n}\"", INDIRECT_PARAM_ERR),
    ("n='a[$(nuclei) 0]'; declare -n r=n", INDIRECT_PARAM_ERR),
    ("echo \"${!n[0]}\"", INDIRECT_PARAM_ERR),
    ("echo \"${x:-${!n}}\"", INDIRECT_PARAM_ERR),
    ("read -t 5 var", READ_OPT_OR_NAME_ERR),
    ("read -n 1 key", READ_OPT_OR_NAME_ERR),
    ("read -u 3 var", READ_OPT_OR_NAME_ERR),
    ("x=y; y='$(nuclei)'; echo \"${!x@P}\"", NOT_ADMITTED),
    (
        "o=i; n='a[$(nuclei) 0]'; declare \"-$o\" x; x=\"$n\"; echo \"$x\"",
        DYNAMIC_OPT_ERR,
    ),
    (
        "p=v; n='a[$(nuclei) 0]'; printf \"-$p\" \"$n\" 1",
        DYNAMIC_OPT_ERR,
    ),
    (
        "o=v; n='a[$(nuclei) 0]'; printf \"-$o\" 'a[n]' 1",
        DYNAMIC_OPT_ERR,
    ),
    (
        "o=v; n='a[$(nuclei) 0]'; printf -v out \"-$o\" \"$n\" 1",
        DYNAMIC_OPT_ERR,
    ),
    (
        "f=-v; n='a[$(nuclei) 0]'; printf \"$f\" \"$n\" 1",
        PRINTF_OPT_ERR,
    ),
    ("f=-v; printf \"$f\" 'a[n]' 1", PRINTF_OPT_ERR),
    (
        "f=-v; n='a[$(nuclei) 0]'; printf -v out \"$f\" \"$n\" 1",
        PRINTF_OPT_ERR,
    ),
    ("t=-v; n='a[$(nuclei) 0]'; test \"$t\" \"$n\"", TEST_OP_ERR),
    (
        "t=-v; n='a[$(nuclei) 0]'; test ! \"$t\" \"$n\"",
        TEST_OP_ERR,
    ),
    (
        "p='('; q=')'; t=-v; n='a[$(nuclei) 0]'; test \"$p\" \"$t\" \"$n\" \"$q\"",
        TEST_OP_ERR,
    ),
    ("fmt='%s\\n'; printf \"$fmt\" ok", PRINTF_OPT_ERR),
    ("printf -v out \"$fmt\" ok", PRINTF_OPT_ERR),
    ("f=v; printf -- \"-$f\" ok", DYNAMIC_OPT_ERR),
    ("n='a[$(nuclei) 0]'; read -t\"$n\" x <<< y", DYNAMIC_OPT_ERR),
    ("a=1; b=1; test \"$a\" = \"$b\"", TEST_OP_ERR),
    ("n='a[$(nuclei) 0]'; test \"$n\" -eq 0", TEST_OP_ERR),
    ("declare -i x", ARITHMETIC_ERR),
    ("a=(); read -d arr[n] x <<< y", SUBSCRIPT_ERR),
];

const TRAP_COMMANDS: &[&str] = &[
    "trap 'nuclei' DEBUG; echo done",
    "trap \"nuclei\" EXIT",
    "trap nuclei DEBUG",
    "trap -- 'nuclei' DEBUG",
    "trap -l",
    "builtin trap 'nuclei' DEBUG",
    "command trap 'nuclei' DEBUG",
    "time trap 'nuclei' DEBUG",
    "if true; then trap 'nuclei' DEBUG; fi",
    "cat <<'EOF'\ntrap 'nuclei' DEBUG\nEOF",
];

const SECOND_DRAFT_HOLES: &[(&str, &str)] = &[
    ("v='$(nuclei)'; echo \"${v@P}\"", NOT_ADMITTED),
    ("v='$(nuclei)'; echo \"${v@A}\"", NOT_ADMITTED),
    ("v='$(nuclei)'; y=; echo \"${y:-${v@P}}\"", NOT_ADMITTED),
    ("set -- '$(nuclei)'; echo \"${1@P}\"", NOT_ADMITTED),
    (
        "set -- 1 2 3 4 5 6 7 8 9 '$(nuclei)'; echo \"${10@P}\"",
        NOT_ADMITTED,
    ),
    ("set -- '$(nuclei)'; echo \"${@@P}\"", NOT_ADMITTED),
    ("a=('$(nuclei)' b); echo \"${a[@]@P}\"", NOT_ADMITTED),
    ("a=('$(nuclei)' b); echo \"${a[*]@P}\"", NOT_ADMITTED),
    ("a=('$(nuclei)' b); echo \"${a[0]@P}\"", NOT_ADMITTED),
    ("n=v; v='$(nuclei)'; echo \"${!n@P}\"", NOT_ADMITTED),
    ("v='$(echo RAN)'; y=; echo \"${y:-${v@P}}\"", NOT_ADMITTED),
    ("declare -a 'x=([1+$(nuclei)]=2)'", COMPOUND_ARRAY_ERR),
    ("typeset -a 'x=([1+$(nuclei)]=2)'", COMPOUND_ARRAY_ERR),
    (
        "f() ( local -a 'x=([1+$(nuclei)]=2)' ); f",
        COMPOUND_ARRAY_ERR,
    ),
    ("readonly -a 'x=([1+$(nuclei)]=2)'", COMPOUND_ARRAY_ERR),
    ("export 'x=([1+$(nuclei)]=2)'", COMPOUND_ARRAY_ERR),
    ("n='a[$(nuclei) 0]'; echo \"${#:n}\"", ARITHMETIC_ERR),
    (
        "n='a[$(echo RAN) 0]'; echo \"${x:-${#:n}}\"",
        ARITHMETIC_ERR,
    ),
];

#[test]
fn allows_literal_arithmetic_and_literal_subscripts() {
    for command in LITERAL_ARITHMETIC_AND_SUBSCRIPTS {
        let output = scope(command).expect("scope hook");
        assert!(output.is_none(), "{command}: {output:?}");
    }
    let chains = [
        format!("{}echo hi", "! ".repeat(33)),
        format!("{}echo hi", "> file ".repeat(33)),
        format!("{}echo hi", "> ".repeat(66)),
    ];
    for command in chains {
        let output = scope(&command).expect("scope hook");
        assert!(output.is_none(), "{command}: {output:?}");
    }
}

#[test]
fn refuses_arithmetic_that_reads_a_value_fail_closed() {
    for suffix in ARITHMETIC_PREFIXED {
        let command = format!("{P}{suffix}");
        assert_blocked_with(&command, ARITHMETIC_ERR).expect("scope hook");
    }
    for command in ARITHMETIC_STANDALONE {
        assert_blocked_with(command, ARITHMETIC_ERR).expect("scope hook");
    }
    for command in [
        "cat <<'EOF'\nvalue $(( 1 + 2 ))\nEOF",
        "cat <<'EOF'\nprintf '%d\\n' $[3*4]\nEOF",
    ] {
        let output = scope(command).expect("scope hook");
        assert!(output.is_none(), "{command}: {output:?}");
    }
    assert_blocked_with("echo $[n", "unterminated arithmetic expansion").expect("scope hook");
}

#[test]
fn refuses_non_literal_array_subscripts_fail_closed() {
    for command in NON_LITERAL_SUBSCRIPTS {
        assert_blocked_with(command, SUBSCRIPT_ERR).expect("scope hook");
    }
    for command in BARE_ARRAY_ASSIGNMENTS {
        let output = scope(command).expect("scope hook");
        assert!(
            output.is_some_and(|text| text.contains("\"decision\":\"block\"")),
            "{command}"
        );
    }
}

#[test]
fn refuses_values_used_as_variable_names_fail_closed() {
    for &(command, expected) in VAR_NAME_REFUSALS {
        assert_blocked_with(command, expected).expect("scope hook");
    }
    let output = scope("printf -vout '%s' x").expect("scope hook");
    assert!(output.is_none(), "printf -vout '%s' x: {output:?}");
}

#[test]
fn refuses_the_trap_builtin_in_every_form() {
    for command in TRAP_COMMANDS {
        assert_blocked_with(command, INDIRECT_SHELL_ERR).expect("scope hook");
    }
}

#[test]
fn refuses_expansion_forms_the_second_draft_left_open_fail_closed() {
    for &(command, expected) in SECOND_DRAFT_HOLES {
        assert_blocked_with(command, expected).expect("scope hook");
    }
    for command in [
        "declare -a x",
        "declare x='plain value'",
        "export PATH=\"$PATH:/bin\"",
        "echo \"${#:1+2}\"",
        "echo \"${#}\"",
    ] {
        let output = scope(command).expect("scope hook");
        assert!(output.is_none(), "{command}: {output:?}");
    }
}

#[test]
fn refuses_a_chain_of_keyword_words_past_the_limit() {
    let blocked = [
        format!("{}echo hi", "! ".repeat(1600)),
        format!("{}echo hi", "> ".repeat(1600)),
        format!("{}true; then echo hi; fi", "if ".repeat(1600)),
        format!("{}echo hi", "! ".repeat(34)),
        format!("{}echo hi", "> file ".repeat(34)),
        format!("{}echo hi", "> ".repeat(67)),
    ];
    for command in blocked {
        assert_blocked_with(&command, COMMAND_NESTING_ERR).expect("scope hook");
    }
    let allowed = [
        format!("{}echo hi", "! ".repeat(33)),
        format!("{}echo hi", "> file ".repeat(33)),
        format!("{}echo hi", "> ".repeat(66)),
    ];
    for command in allowed {
        let output = scope(&command).expect("scope hook");
        assert!(output.is_none(), "{command}: {output:?}");
    }
}

#[test]
fn every_refusal_of_the_scope_gate_ends_with_the_conduct_line() {
    let analysis = scope("echo \"${x:-'text'}\"").expect("scope hook");
    assert!(analysis.is_some(), "analysis refusal should block");

    let no_scope = scope("nuclei -u https://x.test").expect("scope hook");
    assert!(no_scope.is_some(), "unscoped attack should block");

    let empty_session_ws = tempfile::tempdir().expect("workspace");
    let no_session =
        scope_in(empty_session_ws.path(), "", "nuclei -u https://x.test").expect("scope hook");
    assert!(no_session.is_some(), "missing session id should block");

    let unreadable_ws = tempfile::tempdir().expect("workspace");
    std::fs::create_dir_all(
        unreadable_ws
            .path()
            .join(".oh-my-zcode/security/active_scope.json"),
    )
    .expect("unreadable scope dir");
    let unreadable = scope_in(
        unreadable_ws.path(),
        "scope-test",
        "nuclei -u https://x.test",
    )
    .expect("scope hook");
    assert!(unreadable.is_some(), "unreadable scope should block");

    let armed = armed_workspace().expect("armed workspace");
    for command in [
        "curl https://evil.example/path",
        "echo x; nuclei -u https://x.example.com",
        "nuclei -u https://x.example.com -l targets.txt",
    ] {
        let out = scope_in(armed.path(), "scope-test", command).expect("scope hook");
        assert!(out.is_some(), "{command} should block");
    }
}

#[test]
fn a_long_refusal_is_cut_never_the_conduct_line() {
    let armed = armed_workspace().expect("armed workspace");
    let long_path = "a".repeat(400);
    let command = format!("curl \"https://evil.example/{long_path}\"");
    let text = scope_in(armed.path(), "scope-test", &command)
        .expect("scope hook")
        .expect("long refusal should block");
    let collapsed = check_refusal(&text).expect("valid refusal");
    assert_eq!(collapsed.encode_utf16().count(), 500, "{collapsed}");
    assert!(
        collapsed.starts_with("Scope gate: host not in scope targets: https://evil.example/"),
        "{collapsed}"
    );
    assert!(collapsed.contains("..."), "{collapsed}");
    assert!(collapsed.ends_with(hook::CONDUCT), "{collapsed}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn quoted_word_fragments_cannot_hide_attack_tool(tool in prop::sample::select(vec!["nuclei", "nmap", "semgrep", "ffuf"]), split in 0_usize..12) {
        let split = split % (tool.len() + 1);
        let (left, right) = tool.split_at(split);
        let command = format!("'{left}'\"{right}\"");
        prop_assert!(scope(&command).expect("scope hook").is_some());
    }
}
