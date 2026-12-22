import glob, json, os, re, shutil, subprocess, time

GOOD = "__GOOD__"
BAD = "__BAD__"
ALSO = json.loads('__ALSO__')
TESTS = json.loads('__TESTS__')
FILTER = "__FILTER__"
REPO = "https://github.com/AnEntrypoint/bevy"
WORK = "/tmp/bevy-bisect"
OUT = "/kaggle/working/bisect.json"
LAVAPIPE_ICD = "/usr/share/vulkan/icd.d/lvp_icd.json"
TAIL = 1500
STARTED = time.time()
ENV = dict(os.environ, CARGO_HOME="/tmp/cargo", RUSTUP_HOME="/tmp/rustup", CARGO_TARGET_DIR=WORK + "/target", CARGO_TERM_COLOR="never",
           DEBIAN_FRONTEND="noninteractive", XDG_RUNTIME_DIR="/tmp", RUST_BACKTRACE="0")
ENV["PATH"] = "/tmp/cargo/bin:" + ENV["PATH"]
report = {"good": GOOD, "bad": BAD, "tests": TESTS, "verdicts": []}


def log(message):
    print("[%7.1fs] %s" % (time.time() - STARTED, message), flush=True)


def sh(command, cwd=None, timeout=3600):
    done = subprocess.run(command, shell=True, cwd=cwd, env=ENV, capture_output=True, text=True, timeout=timeout)
    if done.returncode != 0:
        raise RuntimeError("%s exited %d: %s" % (command, done.returncode, (done.stdout + done.stderr)[-TAIL:]))
    return done.stdout.strip()


def save():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w") as handle:
        json.dump(report, handle, indent=1)


def setup():
    sh("(apt-get update -qq || true) && apt-get install -y -qq mesa-vulkan-drivers libvulkan1 libasound2-dev libudev-dev pkg-config git curl", timeout=1800)
    if not os.path.exists(LAVAPIPE_ICD):
        found = sorted(glob.glob("/usr/share/vulkan/icd.d/lvp_icd*.json"))
        os.symlink(found[0], LAVAPIPE_ICD)
    sh("curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path", timeout=1800)
    report["rustc"] = sh("rustc --version")
    shutil.rmtree(WORK, ignore_errors=True)
    sh("git clone -q %s %s/repo" % (REPO, WORK), timeout=1800)


def failure_text(text, name):
    block = text.split("---- " + name + " stdout ----")
    if len(block) < 2:
        return None
    body = block[1].split("\n---- ")[0].split("\nfailures:")[0]
    return "\n".join(line for line in body.splitlines() if line.strip() and "stack backtrace" not in line)[:TAIL]


def verdict(commit):
    sh("git -C %s/repo checkout -q -f %s" % (WORK, commit))
    full = sh("git -C %s/repo rev-parse HEAD" % WORK)
    targets = "-p bevy-jayzee -p jayzee-planet --lib --bin bevy-jayzee" if os.path.isdir(WORK + "/repo/crates/planet") else "-p bevy-jayzee --bin bevy-jayzee"
    began = time.time()
    done = subprocess.run("cargo test --no-fail-fast %s %s" % (targets, FILTER), shell=True, cwd=WORK + "/repo", env=ENV, capture_output=True, text=True, timeout=3 * 3600)
    text = done.stdout + done.stderr
    status = {name: ("ok" if re.search(r"^test %s \.\.\. ok$" % re.escape(name), text, re.M) else "FAILED" if re.search(r"^test %s \.\.\. FAILED$" % re.escape(name), text, re.M) else "missing") for name in TESTS}
    summary = [line for line in text.splitlines() if line.startswith("test result:")]
    entry = {"commit": full, "seconds": round(time.time() - began, 1), "exit": done.returncode, "result": " | ".join(summary) if summary else None, "status": status,
             "failures": {name: failure_text(text, name) for name, state in status.items() if state == "FAILED"}}
    if not summary:
        entry["tail"] = text[-TAIL:]
        entry["verdict"] = "skip"
    else:
        entry["verdict"] = "bad" if "FAILED" in status.values() else "good" if all(state == "ok" for state in status.values()) else "skip"
    report["verdicts"].append(entry)
    log("VERDICT %s %s %s %s" % (full[:7], entry["verdict"], entry["result"], json.dumps(status)))
    save()
    return entry["verdict"]


def bisect():
    sh("git -C %s/repo bisect start %s %s" % (WORK, BAD, GOOD))
    for _ in range(64):
        commit = sh("git -C %s/repo rev-parse HEAD" % WORK)
        result = verdict(commit)
        moved = subprocess.run("git -C %s/repo bisect %s" % (WORK, result), shell=True, env=ENV, capture_output=True, text=True).stdout
        found = re.search(r"^([0-9a-f]{40}) is the first bad commit", moved, re.M)
        if found:
            report["firstBad"] = found.group(1)
            report["firstBadLog"] = sh("git -C %s/repo log -1 --format='%%h %%s' %s" % (WORK, found.group(1)))
            return
        if "only skipped commits left" in moved:
            report["firstBad"] = "undetermined: " + moved[-400:]
            return


def main():
    try:
        setup()
        log("setup done " + report["rustc"])
        for commit in ALSO:
            verdict(commit)
        at_bad = verdict(BAD)
        at_good = verdict(GOOD)
        if at_good == "bad":
            report["conclusion"] = "pre-existing: the tests already fail at %s" % GOOD
        elif at_good == "good" and at_bad == "bad":
            bisect()
            report["conclusion"] = "first bad commit %s" % report.get("firstBad")
        else:
            report["conclusion"] = "no bisect: %s is %s and %s is %s" % (GOOD, at_good, BAD, at_bad)
    except Exception as error:
        report["error"] = str(error)[-TAIL:]
        log("ERROR " + report["error"])
    report["totalS"] = round(time.time() - STARTED, 1)
    save()
    log("CONCLUSION " + str(report.get("conclusion")))
    log("DONE")


main()
