using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Threading;
using System.Windows.Forms;

namespace StarbondMap
{
    internal static class TileRetryRegression
    {
        internal static void Check()
        {
            Require(WikiClient.IsTransientDownloadFailure(WebExceptionStatus.Timeout, null), "网络超时应允许重试。");
            Require(WikiClient.IsTransientDownloadFailure(WebExceptionStatus.ProtocolError, 408), "HTTP 408 应允许重试。");
            Require(WikiClient.IsTransientDownloadFailure(WebExceptionStatus.ProtocolError, 429), "HTTP 429 应允许重试。");
            Require(WikiClient.IsTransientDownloadFailure(WebExceptionStatus.ProtocolError, 503), "HTTP 503 应允许重试。");
            Require(!WikiClient.IsTransientDownloadFailure(WebExceptionStatus.ProtocolError, 404), "HTTP 404 应停止重试。");
            Require(!WikiClient.IsTransientDownloadFailure(WebExceptionStatus.TrustFailure, null), "证书错误应停止重试。");

            var tile = new AtlasView.TileEntry { Attempts = 1 };
            tile.RecordFailure(true, 100);
            Require(tile.CanRetry && tile.RetryAfter == 6600, "第一次失败应安排延迟重试。");
            tile.Attempts++;
            tile.RecordFailure(true, 200);
            Require(tile.CanRetry && tile.RetryAfter == 13200, "第二次失败应安排更长的延迟。");
            tile.Attempts++;
            tile.RecordFailure(true, 300);
            Require(!tile.CanRetry && tile.RetryAfter == 0, "第三次失败后应停止自动重试。");
            tile.ReenterViewport();
            Require(tile.CanRetry && tile.Attempts == 0 && tile.RetryAfter == 0, "重新进入视野后应恢复暂时失败的瓦片。");
            tile.Attempts++;
            tile.RecordFailure(false, 400);
            tile.ReenterViewport();
            Require(!tile.CanRetry && tile.RetryAfter == 0, "永久失败的瓦片在重返视野后仍应停止重试。");
            CheckAtlas();
        }

        private static void CheckAtlas()
        {
            const BindingFlags fields = BindingFlags.Instance | BindingFlags.NonPublic;
            var entriesField = typeof(AtlasView).GetField("tiles", fields);
            var centerField = typeof(AtlasView).GetField("center", fields);
            var loadingField = typeof(AtlasView).GetField("loading", fields);
            const string template = "https://wiki-dev-patch-oss.oss-cn-hangzhou.aliyuncs.com/{z}/{x}/{y}.png";
            var map = new MapDefinition("retry-fixture", "瓦片回归", new Size(4096, 4096), null, null, template, 6, 7);
            bool downloads = WikiClient.AllowDownloads;
            var stop = new CancellationTokenSource();
            WikiClient.AllowDownloads = false;
            try
            {
                using (var atlas = new AtlasView { Size = new Size(240, 120) })
                using (var overview = new MapRaster(new Bitmap(64, 64), null, 0))
                using (var output = new Bitmap(atlas.Width, atlas.Height))
                {
                    atlas.SetMap(map, stop.Token);
                    atlas.SetRaster(overview);
                    atlas.Zoom(100);
                    var entries = (Dictionary<Tile, AtlasView.TileEntry>)entriesField.GetValue(atlas);
                    var home = new PointF(2176, 2176);
                    centerField.SetValue(atlas, home);
                    var bounds = new Rectangle(Point.Empty, atlas.Size);
                    atlas.DrawToBitmap(output, bounds);
                    var entry = entries.Single().Value;
                    for (int attempt = 1; attempt <= 3; attempt++)
                    {
                        WaitFor(() => !entry.Loading);
                        Require(entry.Attempts == attempt && !entry.PermanentFailure, "绘制应触发一次离线瓦片加载。");
                        atlas.DrawToBitmap(output, bounds);
                        Require(entry.Attempts == attempt, "同一视野重复绘制不应绕过延迟或上限。");
                        if (attempt == 3) break;
                        entry.RetryAfter = 0;
                        atlas.DrawToBitmap(output, bounds);
                    }

                    centerField.SetValue(atlas, new PointF(2688, 2176));
                    atlas.DrawToBitmap(output, bounds);
                    WaitFor(() => entries.Values.All(item => !item.Loading));
                    var adjacent = entries.Values.Single(item => item != entry);
                    adjacent.Image = new Bitmap(256, 256);
                    using (var graphics = Graphics.FromImage(adjacent.Image)) graphics.Clear(Color.Magenta);
                    atlas.DrawToBitmap(output, bounds);
                    Require(output.GetPixel(atlas.Width / 2, atlas.Height / 2).ToArgb() == Color.Magenta.ToArgb(),
                        "细节瓦片有图像后应覆盖低分辨率底图。");

                    centerField.SetValue(atlas, home);
                    var ui = SynchronizationContext.Current;
                    var completion = new FetchCompletionContext(ui);
                    SynchronizationContext.SetSynchronizationContext(completion);
                    try
                    {
                        atlas.DrawToBitmap(output, bounds);
                        Require(entry.Attempts == 1, "离开后重返视野应通过绘制重新触发加载。");
                        // 离线故障可能在 await 前返回，再安排载入以覆盖切图时的在途回调。
                        for (int retry = 0; !entry.Loading && retry < 20; retry++)
                        {
                            entry.Attempts = 0;
                            entry.RetryAfter = 0;
                            atlas.DrawToBitmap(output, bounds);
                        }
                    }
                    finally { SynchronizationContext.SetSynchronizationContext(ui); }
                    bool inFlight = entry.Loading;
                    atlas.SetMap(new MapDefinition("next-fixture", "下一张地图", map.Size, null, null, template, 6, 7),
                        CancellationToken.None);
                    if (inFlight) WaitFor(() => completion.Delivered);
                    Require(entries.Count == 0 && (int)loadingField.GetValue(atlas) == 0,
                        "切图应清空旧图的瓦片和加载计数。");
                }
            }
            finally
            {
                stop.Cancel();
                stop.Dispose();
                WikiClient.AllowDownloads = downloads;
            }
        }

        private sealed class FetchCompletionContext : SynchronizationContext
        {
            private readonly SynchronizationContext ui;
            internal bool Delivered;

            internal FetchCompletionContext(SynchronizationContext ui) { this.ui = ui; }

            public override void Post(SendOrPostCallback callback, object value)
            {
                ui.Post(state =>
                {
                    callback(state);
                    Delivered = true;
                }, value);
            }
        }

        private static void WaitFor(Func<bool> ready)
        {
            var timer = Stopwatch.StartNew();
            while (!ready() && timer.ElapsedMilliseconds < 3000)
            {
                Application.DoEvents();
                Thread.Sleep(1);
            }
            Require(ready(), "等待瓦片加载完成超时。");
        }

        private static void Require(bool condition, string message)
        {
            if (!condition) throw new InvalidOperationException(message);
        }
    }
}
