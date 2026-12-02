using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace StarbondMap
{
    internal enum RecognitionState { Ready, Missing, Unavailable }

    internal static class RuntimeSetup
    {
        private const string DataResource = "StarbondMap.MapData.zip";
        private const string ChineseBasic = "Language.Basic~~~zh-CN~0.0.1.0";
        private const string ChineseOcr = "Language.OCR~~~zh-CN~0.0.1.0";
        private static readonly object installGate = new object();
        private static Task<string> ocrInstall;

        internal const string ScanStorageUnavailable = "Windows 图鉴存档组件缺失。请通过 Windows 更新修复系统组件。地图和手动记录可继续使用。";

        internal static bool HasScanStorage()
        {
            return File.Exists(Path.Combine(Environment.SystemDirectory, "winsqlite3.dll"));
        }

        internal static bool PrepareMapData(string storage)
        {
            using (Stream stream = typeof(RuntimeSetup).Assembly.GetManifestResourceStream(DataResource))
            {
                if (stream == null) return false;
                string folder = Path.Combine(storage, "地图数据", WikiClient.Version);
                Directory.CreateDirectory(folder);
                using (var archive = new ZipArchive(stream, ZipArchiveMode.Read))
                {
                    foreach (ZipArchiveEntry entry in archive.Entries)
                    {
                        if (entry.FullName != Path.GetFileName(entry.FullName) || entry.Length <= 0 || entry.Length > 10 * 1024 * 1024)
                            throw new InvalidDataException("应用内的地图文件无法校验。");
                        RestoreMapFile(entry, Path.Combine(folder, entry.Name));
                    }
                }
                WikiClient.CacheFolder = folder;
                return true;
            }
        }

        private static void RestoreMapFile(ZipArchiveEntry entry, string target)
        {
            byte[] expected;
            using (Stream input = entry.Open())
            using (var copy = new MemoryStream((int)entry.Length))
            {
                input.CopyTo(copy);
                expected = copy.ToArray();
            }
            var old = new FileInfo(target);
            if (old.Exists && old.Length == expected.Length && File.ReadAllBytes(target).SequenceEqual(expected)) return;

            string temporary = target + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                File.WriteAllBytes(temporary, expected);
                if (File.Exists(target)) File.Replace(temporary, target, null); else File.Move(temporary, target);
            }
            finally { if (File.Exists(temporary)) File.Delete(temporary); }
        }

        internal static Task<string> InstallRecognition()
        {
            lock (installGate)
            {
                if (ocrInstall == null || ocrInstall.IsCompleted) ocrInstall = Task.Run((Func<string>)InstallChineseOcr);
                return ocrInstall;
            }
        }

        private static string InstallChineseOcr()
        {
            try
            {
                RecognitionState state = ScreenText.CheckChineseOcr();
                if (state == RecognitionState.Ready) return null;
                if (state == RecognitionState.Unavailable) return "Windows 识别服务无法启动。可以先打开地图。";
                string script = "$ErrorActionPreference = 'Stop'\ntry {\n" +
                    "$restart = $false\nforeach ($name in @('" + ChineseBasic + "','" + ChineseOcr + "')) {\n" +
                    "if ((Get-WindowsCapability -Online -Name $name).State -ne 'Installed') {\n" +
                    "$result = Add-WindowsCapability -Online -Name $name\n" +
                    "$restart = $restart -or $result.RestartNeeded\n}\n}\n" +
                    "if ($restart) { exit 3010 }\nexit 0\n} catch { exit 1 }";
                var launch = new ProcessStartInfo
                {
                    FileName = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
                    Arguments = "-NoLogo -NoProfile -NonInteractive -EncodedCommand " + Convert.ToBase64String(Encoding.Unicode.GetBytes(script)),
                    Verb = "runas",
                    UseShellExecute = true,
                    WindowStyle = ProcessWindowStyle.Hidden,
                    WorkingDirectory = Environment.SystemDirectory
                };
                using (Process process = Process.Start(launch))
                {
                    if (process == null) return "Windows 没有启动安装。可以重试，或先打开地图。";
                    process.WaitForExit();
                    int code = process.ExitCode;
                    if (ScreenText.CheckChineseOcr() == RecognitionState.Ready) return null;
                    if (code == 3010) return "Windows 要求重启。重启电脑后，再打开辅助。";
                    if (code == 0) return "Windows 已完成安装。请重新打开辅助，再检查识别是否就绪。";
                    Trace.TraceWarning("Windows 文字识别组件安装未完成，退出代码 {0}。", code);
                    return "Windows 安装未完成。请联网后重试，或先打开地图。";
                }
            }
            catch (Win32Exception error)
            {
                if (error.NativeErrorCode == 1223) return "Windows 授权已取消。要安装，请点重试并选择「是」。";
                Trace.TraceWarning("无法启动简体中文识别安装。{0}", error.Message);
                return "Windows 未能启动安装。可以重试，或先打开地图。";
            }
            catch (Exception error)
            {
                Trace.TraceWarning("无法安装简体中文识别。{0}", error.GetBaseException().Message);
                return "简体中文识别没装好。可以重试，或先打开地图。";
            }
        }
    }

    internal sealed class RecognitionSetupDialog : Form
    {
        private readonly Label message;
        private readonly Button install;
        private readonly ProgressBar progress;
        private readonly Func<Task<string>> installComponent;

        internal RecognitionSetupDialog(Func<Task<string>> installComponent)
        {
            this.installComponent = installComponent;
            Text = "准备账号和图鉴识别";
            BackColor = Theme.Mist;
            ForeColor = Theme.Ink;
            Font = new Font("Microsoft YaHei UI", 10f);
            AutoScaleMode = AutoScaleMode.Dpi;
            ClientSize = new Size(414, 173);
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterParent;
            ShowInTaskbar = false;
            MinimizeBox = MaximizeBox = false;

            var title = new Label { Text = "安装简体中文识别", Font = Theme.StrongFont, AutoSize = true, Location = new Point(20, 18) };
            message = new Label
            {
                Text = "读取账号和扫描图鉴需要 Windows 简体中文识别。点安装后，在 Windows 授权窗口选择「是」。",
                Location = new Point(20, 48), Size = new Size(374, 59), ForeColor = Theme.SoftInk
            };
            progress = new ProgressBar { Location = new Point(20, 111), Size = new Size(374, 8), Style = ProgressBarStyle.Marquee, Visible = false };
            install = new MapButton { Text = "安装并继续", Size = new Size(143, 32), Location = new Point(250, 129) };
            install.Click += InstallClicked;
            var later = new MapButton { Text = "先用地图", DialogResult = DialogResult.Cancel, Size = new Size(108, 32), Location = new Point(134, 129) };
            AcceptButton = install;
            CancelButton = later;
            Controls.AddRange(new Control[] { title, message, progress, later, install });
        }

        private async void InstallClicked(object sender, EventArgs e)
        {
            if (!install.Enabled) return;
            install.Enabled = false;
            progress.Visible = true;
            message.Text = "正在等待 Windows 授权和安装。可以先关闭此窗口使用地图。";
            string error = await installComponent();
            if (IsDisposed || Disposing) return;
            if (error == null)
            {
                DialogResult = DialogResult.OK;
                Close();
                return;
            }
            progress.Visible = false;
            message.Text = error;
            install.Text = "重试安装";
            install.Enabled = true;
        }
    }
}
