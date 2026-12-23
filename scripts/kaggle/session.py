import base64, glob, json, os, shutil, subprocess, sys, time

OUT = os.environ.get("BEVY_WEB_OUT", "/kaggle/working")
RELEASE = "https://github.com/AnEntrypoint/bevy/releases/download/planet-builds/planet-%s.tar.gz"
NODE = "v24.12.0"
NVIDIA_ICD = "/etc/vulkan/icd.d/nvidia_icd.json"
NVIDIA_URLS = ("https://us.download.nvidia.com/tesla/{v}/NVIDIA-Linux-x86_64-{v}.run", "https://download.nvidia.com/XFree86/Linux-x86_64/{v}/NVIDIA-Linux-x86_64-{v}.run")
ENV = dict(os.environ, DEBIAN_FRONTEND="noninteractive", XDG_RUNTIME_DIR="/tmp", CHROME_PATH="/usr/bin/google-chrome")
STARTED = time.time()


def log(message):
    print("[%7.1fs] %s" % (time.time() - STARTED, message), flush=True)


def lighten(folder):
    from PIL import Image
    for path in glob.glob(folder + "/**/*.png", recursive=True):
        if os.path.getsize(path) > 100000:
            Image.open(path).convert("RGB").save(path[:-4] + ".jpg", quality=82)
            os.remove(path)


def sh(command, timeout=1800, check=True):
    done = subprocess.run(command, shell=True, env=ENV, capture_output=True, text=True, timeout=timeout)
    text = (done.stdout + done.stderr).strip()
    if check and done.returncode != 0:
        raise RuntimeError("%s exited %d: %s" % (command[:200], done.returncode, text[-2000:]))
    return text


def fetch_build(sha, target):
    os.makedirs(target)
    sh("curl -sfL --retry 3 %s | tar -xz -C %s" % (RELEASE % sha, target))
    open(target + "/.complete", "w").close()


def prepare_browser(results):
    sh("(apt-get update -qq || true) && apt-get install -y -qq vulkan-tools libvulkan1 curl xz-utils")
    sh("curl -sfL -o /tmp/chrome.deb https://dl.google.com/linux/direct/google-chrome-stable_current_amd64.deb && apt-get install -y -qq /tmp/chrome.deb")
    sh("mkdir -p /tmp/node && curl -sfL https://nodejs.org/dist/%s/node-%s-linux-x64.tar.xz | tar -xJ -C /tmp/node --strip-components=1" % (NODE, NODE))
    ENV["PATH"] = "/tmp/node/bin:" + ENV["PATH"]
    results["chrome"] = sh("google-chrome --version")
    results["cpu"] = sh("grep -m1 'model name' /proc/cpuinfo; nproc")
    driver = sh("nvidia-smi --query-gpu=driver_version --format=csv,noheader", check=False).splitlines()
    if driver and driver[0][:1].isdigit():
        for url in NVIDIA_URLS:
            if subprocess.run("curl -sfL -o /tmp/nvidia.run " + url.format(v=driver[0].strip()), shell=True).returncode == 0:
                break
        sh("sh /tmp/nvidia.run --no-kernel-module --no-x-check --no-nouveau-check --silent --install-libglvnd --no-questions --accept-license --no-backup --no-systemd --no-check-for-alternate-installs --skip-depmod; ldconfig", timeout=2400, check=False)
    if os.path.exists(NVIDIA_ICD):
        ENV["VK_ICD_FILENAMES"] = NVIDIA_ICD
    results["vulkan"] = sh("vulkaninfo --summary 2>&1 | grep -E 'deviceName|driverInfo'", check=False)
    if "deviceName" not in results["vulkan"]:
        raise RuntimeError("no Vulkan device after the driver install: " + sh("nvidia-smi -L 2>&1; vulkaninfo --summary 2>&1 | tail -4", check=False)[-400:])
