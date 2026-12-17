import json, os, subprocess

OUT = os.environ.get("BEVY_PROBE_OUT", "/kaggle/working/probe.json")
TAIL = 2500
ENV = dict(os.environ, DEBIAN_FRONTEND="noninteractive")
NVIDIA_URLS = ("https://us.download.nvidia.com/tesla/{v}/NVIDIA-Linux-x86_64-{v}.run", "https://download.nvidia.com/XFree86/Linux-x86_64/{v}/NVIDIA-Linux-x86_64-{v}.run")
report = {}


def sh(name, command, timeout=1800, env=None):
    done = subprocess.run(command, shell=True, capture_output=True, text=True, timeout=timeout, env=env or ENV)
    report[name] = {"exit": done.returncode, "out": (done.stdout + done.stderr)[-TAIL:]}
    print("== %s (exit %d)\n%s" % (name, done.returncode, report[name]["out"]), flush=True)
    return done


def vulkan(name, icd):
    env = dict(ENV, VK_ICD_FILENAMES=icd, XDG_RUNTIME_DIR="/tmp")
    return sh(name, "vulkaninfo --summary 2>&1 | grep -E 'GPU[0-9]|deviceName|deviceType|driverName|driverInfo|apiVersion|ERROR|error' | head -40", env=env)


def egl(name, vendor):
    env = dict(ENV, __EGL_VENDOR_LIBRARY_FILENAMES=vendor, EGL_PLATFORM="surfaceless")
    return sh(name, "eglinfo -B 2>&1 | head -60", env=env)


sh("nvidia-smi", "nvidia-smi; nvidia-smi --query-gpu=name,driver_version,display_mode,compute_mode --format=csv")
sh("env", "env | grep -E '^NVIDIA_|^CUDA|^LD_LIBRARY' | sort")
sh("devices", "ls -la /dev/nvidia* /dev/dri 2>&1")
sh("mounted-libs", "ldconfig -p | grep -E 'nvidia|libEGL|libGLX|libGL\\.|libvulkan' ; grep -E 'nvidia|libEGL|libGLX' /proc/self/mountinfo | awk '{print $5}' | head -60")
sh("icd-dirs", "ls -la /usr/share/vulkan/icd.d /etc/vulkan/icd.d /usr/share/glvnd/egl_vendor.d /usr/share/egl/egl_external_platform.d 2>&1")
sh("apt", "(apt-get update -qq || true) && apt-get install -y -qq vulkan-tools mesa-utils mesa-utils-bin libegl1 libgl1 libglvnd0 libvulkan1 kmod pkg-config 2>&1 | tail -5")
driver = subprocess.run("nvidia-smi --query-gpu=driver_version --format=csv,noheader", shell=True, capture_output=True, text=True).stdout.strip().splitlines()
driver = driver[0].strip() if driver else ""
report["driver"] = driver
vulkan("vulkan-as-mounted", "/usr/share/vulkan/icd.d/nvidia_icd.json")
egl("egl-as-mounted", "/usr/share/glvnd/egl_vendor.d/10_nvidia.json")
if driver:
    for url in NVIDIA_URLS:
        fetched = sh("download", "curl -sfL -o /tmp/nvidia.run %s && ls -la /tmp/nvidia.run" % url.format(v=driver))
        if fetched.returncode == 0:
            break
    sh("installer", "sh /tmp/nvidia.run --no-kernel-module --no-x-check --no-nouveau-check --silent --install-libglvnd --no-questions --accept-license --no-backup --no-systemd --no-check-for-alternate-installs --skip-depmod 2>&1 | tail -30; tail -60 /var/log/nvidia-installer.log", timeout=2400)
    sh("ldconfig", "ldconfig; ldconfig -p | grep -E 'libGLX_nvidia|libEGL_nvidia|libnvidia-glcore|libnvidia-glvkspirv|libnvidia-gpucomp|libnvidia-eglcore'")
    sh("icd-after-installer", "ls -la /usr/share/vulkan/icd.d /etc/vulkan/icd.d /usr/share/glvnd/egl_vendor.d 2>&1; cat /usr/share/vulkan/icd.d/nvidia_icd.json /etc/vulkan/icd.d/nvidia_icd.json 2>/dev/null")
    for icd in ("/usr/share/vulkan/icd.d/nvidia_icd.json", "/etc/vulkan/icd.d/nvidia_icd.json"):
        if os.path.exists(icd):
            vulkan("vulkan-after-installer " + icd, icd)
    egl("egl-after-installer", "/usr/share/glvnd/egl_vendor.d/10_nvidia.json")
    sh("egl-device-platform", "EGL_PLATFORM=device __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/10_nvidia.json eglinfo -B 2>&1 | head -40")
    sh("modeset-node", "test -e /dev/nvidia-modeset || mknod -m 666 /dev/nvidia-modeset c 195 254; ls -la /dev/nvidia-modeset")
    for icd in ("/usr/share/vulkan/icd.d/nvidia_icd.json", "/etc/vulkan/icd.d/nvidia_icd.json"):
        if os.path.exists(icd):
            vulkan("vulkan-with-modeset " + icd, icd)
    sh("strace-vulkan", "apt-get install -y -qq strace >/dev/null 2>&1; VK_ICD_FILENAMES=/etc/vulkan/icd.d/nvidia_icd.json:/usr/share/vulkan/icd.d/nvidia_icd.json strace -f -e trace=openat,ioctl -o /tmp/vk.strace vulkaninfo --summary >/dev/null 2>&1; grep -E 'nvidia|ENOENT|EPERM|EACCES|EINVAL' /tmp/vk.strace | grep -vE 'locale|gconv|\\.cache' | tail -40")
os.makedirs(os.path.dirname(OUT), exist_ok=True)
with open(OUT, "w") as handle:
    json.dump(report, handle, indent=1)
