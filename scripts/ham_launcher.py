"""Keep the Windows window and active session alive while refreshing its content."""
import ctypes
from pathlib import Path
import runpy
import sys
import tkinter as tk
from tkinter import messagebox

ROOT = Path(__file__).resolve().parents[1]


class Launcher:
    def __init__(self, window, check=False):
        self.window = window
        self.check = check
        self.child = None
        self.log = None
        self.page = None
        self.window.title("HAM-VODKA Lite")
        self.window.configure(bg="#111821")
        self.window.resizable(False, False)
        self.window.protocol("WM_DELETE_WINDOW", self.close)
        self.reload()
        if not check:
            self.window.after(800, self.poll)

    def reload(self):
        # Read fresh source even when the file timestamp hasn't changed.
        # Swap only after the new page has been built successfully.
        old = self.page
        try:
            module = runpy.run_path(str(ROOT / "scripts/ham_panel.py"))
            selected = old.selected() if old else None
            page = module["Panel"](self, ROOT, selected)
            if old:
                page.refreshed()
        except Exception as error:
            if self.check:
                raise
            messagebox.showerror("Atualização local", str(error), parent=self.window)
            if old is None:
                self.window.destroy()
            return
        self.page = page
        if old:
            old.destroy()
        page.pack(fill="both", expand=True)
        self.window.title("HAM-VODKA Lite  " + page.version)

    def poll(self):
        if self.child is not None:
            result = self.child.poll()
            if result is not None:
                self.child = None
                self.page.finished(result)
        self.window.after(800, self.poll)

    def close(self):
        if self.child is not None:
            if not messagebox.askyesno("Sessão em andamento",
                                       "Fechar só o iniciador? O jogo e a coleta continuarão em execução."):
                return
        self.window.destroy()


def main():
    check = sys.argv[1:] == ["--check"]
    if sys.argv[1:] and not check:
        return 2
    ctypes.windll.user32.SetProcessDPIAware()
    window = tk.Tk()
    window.withdraw()
    app = Launcher(window, check)
    if check:
        for i in range(len(app.page.profiles)):
            app.page.select(i)
            app.page.validate_files()
            app.reload()
            assert app.page.index == i
        window.destroy()
    elif app.page is not None:
        window.update_idletasks()
        window.deiconify()
        window.mainloop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
