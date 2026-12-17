"""Reloadable HAM launcher panel. No title paths are stored in the profile file."""
from datetime import datetime
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tkinter as tk
from tkinter import messagebox

BG, SURFACE, FG, MUTED, MINT = "#111821", "#202c39", "#f2f6fa", "#b3c3d4", "#69e8be"


def config(root):
    data = json.loads((root / "scripts/ham_profiles.json").read_text(encoding="utf-8-sig"))
    if not re.fullmatch(r"\d+\.\d+", data["version"]) or not data["profiles"]:
        raise ValueError("Versão ou lista de perfis inválida.")
    ids = set()
    for profile in data["profiles"]:
        key = profile["id"]
        if key in ids or not re.fullmatch("[a-z0-9_-]+", key):
            raise ValueError("Identificador inválido ou repetido.")
        ids.add(key)
        if not re.fullmatch(r"ham\d+/[a-z0-9_-]+", profile["shader"]):
            raise ValueError("Pasta de shaders inválida.")
        settings = data["settings"] | profile["settings"]
        if not all(re.fullmatch(r"(LARP|HAM)_[A-Z0-9_]+", k) and isinstance(v, str)
                   for k, v in settings.items()) or settings.get("LARP_DROP_UNBUILT_RT") != "1":
            raise ValueError("Configuração inválida ou proteção RT ausente.")
        profile["settings"] = settings
        engine = profile.get("engine", "ham8")
        if engine not in ("ham8", "ham15", "ham17", "ham18", "ham19", "ham21", "ham22") or "HAM_ENGINE" in settings:
            raise ValueError("Motor inválido.")
        if engine in ("ham21", "ham22") and settings.get("LARP_LATE_MOST") not in {"32", "64", "96", "128", "256"}:
            raise ValueError("Limite de listas do motor inv\u00e1lido.")
        profile["engine"] = engine
        profile["folder"] = root / "target" / profile["shader"] / "ham-no-dxr"
        if not all(isinstance(profile.get(field), str) and profile[field].strip()
                   for field in ("description", "label")):
            raise ValueError("Perfil sem nome ou descrição.")
    return data["version"], data["profiles"]


def game_path(root):
    saved = root / ".ham-game.local.txt"
    if not saved.is_file():
        raise ValueError("Caminho do jogo não configurado.")
    path = Path(saved.read_text(encoding="utf-8-sig").strip().strip('"'))
    if not path.is_absolute() or path.suffix.lower() != ".exe" or not path.is_file():
        raise ValueError("Executável salvo não encontrado.")
    return path


def validate(root, profile):
    base = "target/" + profile["engine"]
    for name in ("scripts/ham_cpu.py", base + "/vodka.exe", base + "/D3D12/D3D12Core.dll",
                 base + "/fsr/amd_fidelityfx_loader_dx12.dll",
                 base + "/fsr/amd_fidelityfx_upscaler_dx12.dll"):
        if not (root / name).is_file():
            raise ValueError("Arquivo ausente — " + name)
    base = root / "target/ham6/ham-no-dxr"
    expected = {p.name for p in base.iterdir() if p.suffix in (".dxil", ".interface")}
    if len(expected) != 113 or not all((profile["folder"] / f).is_file() for f in expected):
        raise ValueError("Conjunto de shaders incompleto. Tente atualizar após a compilação.")
    return game_path(root)


def launch(root, version, profile):
    game = validate(root, profile)
    settings = profile["settings"]
    env = os.environ.copy()
    # An inherited experiment must not change an older control profile.
    for key in ("HAM_STRICT_LISTS", "LARP_LATE_MOST", "HAM_DISPATCH_MARKERS"):
        env.pop(key, None)
    if profile["engine"] == "ham22":
        # A control run must not inherit experimental overrides.
        for name in tuple(env):
            if name.startswith("HAM_FX_") or name == "HAM_TREE_TESSELLATION":
                env.pop(name)
    for key, value in settings.items():
        if value:
            env[key] = value
        else:
            env.pop(key, None)
    folder = root / "logs"
    folder.mkdir(exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    log = folder / ("ham-" + version.replace(".", "") + "-" + profile["id"] + "-" + stamp + ".log")
    env.update(GAME=str(game), LOG=str(log), LARP_SHADER_REPLACE=str(profile["folder"]),
               HAM_ENGINE=profile["engine"], HAM_SESSION_REPORT="1",
               LARP_FSR_PATH=str(root / "target" / profile["engine"] / "fsr"))
    header = (f"HAM {version} Lite - {profile['id']} - {profile['shader'].split('/')[-1]} "
              f"- textura {env['LARP_TEXTURE_DETAIL']} - escala {env['LARP_UPSCALER_SCALE']} "
              f"- nitidez {env['LARP_SHARPENING']} - draw {env['LARP_DRAW_SCALE']} - curva SDR {env['HAM_SDR_CURVE']} "
              f"- GPU times {env['LARP_CARD_TIMES']} - {env['HAM_CARD_MB']}/2048 MiB "
              f"- detile_gpu {env['LARP_GPU_DETILE']} - workers {env['LARP_SUBRENDER_WORKERS']} "
              f"- placement {env['LARP_LITE_PLACEMENT_PERCENT']} "
              f"- mip {env['LARP_MIP_BIAS']} - trace_ms {env.get('LARP_THIN_TRACE_MS', '0')} "
              f"- engine {env['HAM_ENGINE']} - cap {env['LARP_FRAME_RATE']} "
              f"- crowd {env.get('LARP_CROWD_DENSITY', 'default')} "
              f"- traffic {env.get('LARP_TRAFFIC_DENSITY', 'default')} "
              f"- strict {env.get('HAM_STRICT_LISTS', '0')} - dred {env.get('LARP_D3D12_DRED', 'off')} "
              f"- async_compute {env.get('LARP_ASYNC_COMPUTE', 'default')} "
              f"- submit_ahead {env.get('LARP_SUBMIT_AHEAD', 'default')} "
              f"- late_most {env.get('LARP_LATE_MOST', 'legacy')} "
              f"- dispatch_markers {env.get('HAM_DISPATCH_MARKERS', '0')} "
              f"- tree_tessellation {env.get('HAM_TREE_TESSELLATION', 'default')}\n")
    with log.open("xb", buffering=0) as output:
        output.write(header.encode())
        child = subprocess.Popen([Path(sys.executable).with_name("python.exe"), "-I", "-B",
                                  root / "scripts/ham_cpu.py", "--run"], cwd=root, env=env,
                                 stdin=subprocess.DEVNULL, stdout=output, stderr=subprocess.STDOUT,
                                 creationflags=subprocess.CREATE_NO_WINDOW)
    return child, log


def session_status(log, result):
    text = "Sessão encerrada." if not result else f"Encerrado com código {result}."
    try:
        stats = json.loads(log.with_suffix(".summary.json").read_text(encoding="utf-8"))
        if stats["device_removed_logged"]:
            code = stats.get("removal_code")
            text = (f"Falha da GPU ({code})." if isinstance(code, str) and re.fullmatch(r"0x[\da-fA-F]{8}", code)
                    else "Falha da GPU registrada.")
        if stats["present_fps"] is not None:
            fps = f"{stats['present_fps']:.1f}".replace(".", ",")
            reports = stats["paired_present_reports"]
            unit = "intervalo" if reports == 1 else "intervalos"
            pauses = stats.get("logged_hitches_ge_200ms")
            suffix = ""
            if isinstance(pauses, int):
                suffix = f" {pauses} {'pausa' if pauses == 1 else 'pausas'} de 200 ms ou mais."
            return f"{text} Média de {fps} FPS em {reports} {unit}.{suffix}"
    except (OSError, ValueError, KeyError, TypeError):
        pass
    return text + " Registro em logs/" + log.name


class Panel(tk.Frame):
    def __init__(self, app, root, selected):
        self.version, self.profiles = config(root)
        self.app, self.root = app, root
        super().__init__(app.window, bg=BG, padx=24, pady=20)
        self.columnconfigure((0, 1), weight=1, uniform="profiles")
        self.label("HAM-VODKA  Lite", 19, FG, True).grid(row=0, column=0, sticky="w")
        self.button("↻  Atualizar", app.reload).grid(row=0, column=1, sticky="e")
        self.label("v" + self.version + "    /    GTX 1650    /    720p", 10, MINT).grid(
            row=1, columnspan=2, sticky="w", pady=(2, 19))
        self.label("Perfil de execução", 11, FG, True).grid(row=2, columnspan=2, sticky="w", pady=(0, 6))
        self.buttons = []
        for i, profile in enumerate(self.profiles):
            btn = self.button(f"{i+1}   {profile['label']}", lambda n=i: self.select(n))
            btn.configure(anchor="w", width=23, pady=1 if len(self.profiles) > 26 else (3 if len(self.profiles) > 12 else 9))
            btn.grid(row=3+i//2, column=i%2, sticky="ew", padx=(0, 5) if not i%2 else (5, 0), pady=1 if len(self.profiles) > 30 else 2)
            self.buttons.append(btn)
        row = 3 + (len(self.profiles)+1)//2
        self.info = self.label("", 10, MUTED)
        self.info.configure(height=2, anchor="w", justify="left", wraplength=470)
        self.info.grid(row=row, columnspan=2, sticky="ew", pady=6)
        self.start_button = self.button("Iniciar jogo", self.start)
        self.start_button.configure(bg=MINT, fg=BG, pady=12)
        self.start_button.grid(row=row+1, columnspan=2, sticky="ew")
        self.status = self.label("", 10, MUTED)
        self.status.configure(height=2, anchor="w", justify="left", wraplength=470)
        self.status.grid(row=row+2, columnspan=2, sticky="ew", pady=(8, 0))
        preferred = selected or "stable161226"
        self.select(next((i for i, p in enumerate(self.profiles) if p["id"] == preferred), 0))

    def label(self, text, size, color, bold=False):
        return tk.Label(self, text=text, font=("Segoe UI", size, "bold" if bold else "normal"),
                        fg=color, bg=BG, borderwidth=0, padx=0)

    def button(self, text, cmd):
        return tk.Button(self, text=text, font=("Segoe UI", 10, "bold"), command=cmd, bg=SURFACE,
                         activebackground="#365267", activeforeground=FG, fg=FG, relief="flat",
                         borderwidth=0, cursor="hand2", padx=12, pady=9)

    def selected(self):
        return self.profiles[self.index]["id"]

    def validate_files(self):
        return validate(self.root, self.profiles[self.index])

    def select(self, index):
        self.index = index
        for i, btn in enumerate(self.buttons):
            btn.configure(bg="#19463f" if i == index else SURFACE, fg=MINT if i == index else FG)
        self.info.configure(text=self.profiles[index]["description"])
        self.update_status("Caminho salvo encontrado. Pronto para iniciar.")

    def update_status(self, text):
        active = self.app.child is not None
        self.start_button.configure(state="disabled", text="Jogo em execução" if active else "Iniciar jogo")
        if not active:
            try:
                self.validate_files()
            except (ValueError, OSError) as error:
                self.status.configure(text=str(error), fg="#ffb482")
                return
            self.start_button.configure(state="normal")
        self.status.configure(text=text if not active else "Sessão em andamento. Mudanças valem no próximo início.",
                              fg=MUTED)

    def refreshed(self):
        stamp = datetime.now().strftime("%H:%M:%S")
        self.update_status("Atualizado às " + stamp + " com os arquivos locais.")
        if self.app.child is not None:
            self.status.configure(text="Atualizado às " + stamp + ". Mudanças valem no próximo início.")

    def start(self):
        if self.app.child is not None or self.app.check:
            return
        try:
            self.app.child, self.app.log = launch(self.root, self.version, self.profiles[self.index])
        except (OSError, ValueError, KeyError) as error:
            messagebox.showerror("Falha ao iniciar", str(error), parent=self.app.window)
            return
        self.update_status("")

    def finished(self, result):
        self.update_status(session_status(self.app.log, result))
