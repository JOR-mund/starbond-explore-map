using System;
using System.Drawing;
using System.IO;
using System.Net;
using System.Security.Principal;
using System.Threading;
using System.Windows.Forms;

namespace StarbondMap
{
    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
            if (args.Length == 2 && args[0] == "--self-test") return RunSelfTest(args[1]);
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            if (Environment.OSVersion.Version.Major < 10)
            {
                MessageBox.Show("当前 Windows 缺少系统运行组件。请在更新过的 64 位 Windows 10 或 Windows 11 上打开辅助。",
                    "星原探索地图", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return 1;
            }
            string user;
            using (WindowsIdentity identity = WindowsIdentity.GetCurrent()) user = identity.User.Value;
            bool first;
            using (var instance = new Mutex(true, "Global\\StarbondExploreMap-" + user, out first))
            {
                if (!first)
                {
                    MessageBox.Show("星原探索地图已经打开。", "星原探索地图", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return 0;
                }
                try
                {
                    string saveDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "星原探索地图");
                    if (!PrepareMapData(saveDir)) return 1;
                    using (Stream iconSource = typeof(Program).Assembly.GetManifestResourceStream("StarbondMap.AppIcon.ico"))
                    using (var icon = new Icon(iconSource))
                    using (var form = new MainWindow(Path.Combine(saveDir, "progress.json")))
                    {
                        form.Icon = icon;
                        Application.Run(form);
                    }
                }
                finally { instance.ReleaseMutex(); }
            }
            return 0;
        }

        private static bool PrepareMapData(string saveDir)
        {
            while (true)
            {
                try
                {
                    if (!RuntimeSetup.PrepareMapData(saveDir))
                    {
                        MessageBox.Show("这个发布文件缺少内置地图和图鉴。请重新解压下载的发布包，再双击 StarbondMap.exe。",
                            "星原探索地图", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                        return false;
                    }
                    return true;
                }
                catch (Exception error)
                {
                    if (!(error is IOException || error is UnauthorizedAccessException || error is InvalidDataException)) throw;
                    System.Diagnostics.Trace.TraceWarning("启动时无法准备地图资料。{0}", error.Message);
                    if (MessageBox.Show("没能准备好地图和图鉴数据。请检查磁盘空间和 Windows 写入权限，再点重试。",
                        "星原探索地图", MessageBoxButtons.RetryCancel, MessageBoxIcon.Warning) != DialogResult.Retry) return false;
                }
            }
        }

        private static int RunSelfTest(string report)
        {
            string scratch = Path.Combine(Path.GetTempPath(), "starbond-bundle-test-" + Guid.NewGuid().ToString("N"));
            try
            {
                if (!RuntimeSetup.PrepareMapData(scratch)) throw new InvalidDataException("发布版本缺少地图数据。");
                WikiClient.AllowDownloads = false;
                GameWindow.AllowDiscovery = false;
                return SelfTest.Run(report);
            }
            catch (Exception error)
            {
                File.WriteAllText(report, "失败  发布数据准备  " + error.GetBaseException().Message);
                return 1;
            }
            finally { if (Directory.Exists(scratch)) Directory.Delete(scratch, true); }
        }
    }
}
