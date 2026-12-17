// Small Windows entry point. The editable launcher and profiles stay on disk.
// Build from the project root with the Windows .NET Framework compiler.
using System;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;

internal static class HamLauncher {
    [STAThread]
    static int Main(string[] args) {
        bool check = args.Length == 1 && args[0] == "--check";
        if (args.Length != 0 && !check) return 2;
        try {
            string root = AppDomain.CurrentDomain.BaseDirectory;
            string python = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                                         @"Programs\Python\Python312\pythonw.exe");
            if (!File.Exists(python))
                python = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
                                      @"AppData\Local\Programs\Python\Python312\pythonw.exe");
            if (!File.Exists(python)) throw new FileNotFoundException("Python 3.12 não encontrado.");
            if (!File.Exists(Path.Combine(root, @"scripts\ham_launcher.py")))
                throw new FileNotFoundException("Mantenha o executável na pasta do projeto.");
            var info = new ProcessStartInfo(python, @"-I -B scripts\ham_launcher.py" + (check ? " --check" : ""));
            info.WorkingDirectory = root;
            info.UseShellExecute = false;
            info.CreateNoWindow = true;
            using (var child = Process.Start(info)) {
                if (!check) return 0;
                child.WaitForExit();
                return child.ExitCode;
            }
        } catch (Exception e) {
            if (!check) MessageBox.Show(e.Message, "HAM-VODKA Lite", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }
}
