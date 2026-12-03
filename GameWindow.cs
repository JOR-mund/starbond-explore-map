using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace StarbondMap
{
    internal sealed class AccountPointOccludedException : InvalidOperationException
    {
        internal AccountPointOccludedException() : base("游戏按钮被其他窗口遮挡，请重新开始。") { }
    }

    internal static class AppClock
    {
        private static readonly Stopwatch Timer = Stopwatch.StartNew();
        internal static long Now { get { return Timer.ElapsedMilliseconds + 1; } }
    }

    internal struct WindowIdentity : IEquatable<WindowIdentity>
    {
        private readonly IntPtr handle;
        private readonly uint process;
        internal WindowIdentity(IntPtr handle, uint process) { this.handle = handle; this.process = process; }
        public bool Equals(WindowIdentity other) { return handle == other.handle && process == other.process; }
    }

    internal sealed class CaptureQueue
    {
        internal sealed class Request
        {
            internal readonly WindowIdentity Target;
            internal readonly long Deadline;
            private volatile bool cancelled;
            internal Request(WindowIdentity target, long deadline) { Target = target; Deadline = deadline; }
            internal bool CanSample { get { return !cancelled && AppClock.Now <= Deadline; } }
            internal void Cancel() { cancelled = true; }
        }

        private readonly List<Request> outstanding = new List<Request>();
        private Request active;

        internal bool Busy { get { return active != null; } }
        internal bool HasOutstanding(WindowIdentity target) { return outstanding.Exists(request => request.Target.Equals(target)); }
        internal bool Overdue(long now) { return active != null && now > active.Deadline; }
        internal void Reset()
        {
            if (active != null) active.Cancel();
            active = null;
        }

        internal Request Start(WindowIdentity target, long deadline)
        {
            if (active != null || outstanding.Count >= 3) return null;
            int forTarget = 0;
            foreach (Request request in outstanding) if (request.Target.Equals(target)) forTarget++;
            // 为下一次连接留一个席位，旧 HWND 受阻时仍可读取新的窗口。
            if (forTarget >= 2) return null;
            active = new Request(target, deadline);
            outstanding.Add(active);
            return active;
        }

        internal bool Finish(Request request, long now)
        {
            outstanding.Remove(request);
            if (active != request) return false;
            active = null;
            return now <= request.Deadline;
        }
    }

    internal enum PairedWindow { None, Map, Game }

    internal sealed class WindowMinimizeLink
    {
        internal struct Change
        {
            internal readonly PairedWindow Target;
            internal readonly bool Minimized;
            internal Change(PairedWindow target, bool minimized) { Target = target; Minimized = minimized; }
        }

        private bool agreedMinimized;
        private Change pending;
        private bool posted;
        private long started, retryAt;
        internal bool Pending { get { return pending.Target != PairedWindow.None; } }
        internal bool Delayed(long now) { return Pending && (!posted || now - started >= 1600); }

        internal void Reset(bool minimized = false)
        {
            agreedMinimized = minimized;
            pending = new Change();
            retryAt = 0;
        }

        internal Change Observe(bool mapMinimized, bool gameMinimized, long now)
        {
            if (Pending)
            {
                bool followerIsMap = pending.Target == PairedWindow.Map;
                bool follower = followerIsMap ? mapMinimized : gameMinimized;
                bool leader = followerIsMap ? gameMinimized : mapMinimized;
                PairedWindow target = pending.Target;
                // 在异步窗口请求落地前，等待响应，不把落后的状态当成用户操作。
                if (follower != pending.Minimized && (posted || now < retryAt)) return new Change();
                pending = new Change();
                if (leader != follower) return Begin(target, leader, now);
            }
            if (mapMinimized == gameMinimized)
            {
                agreedMinimized = mapMinimized;
                return new Change();
            }
            if (now < retryAt) return new Change();
            PairedWindow unchanged = mapMinimized == agreedMinimized ? PairedWindow.Map : PairedWindow.Game;
            return Begin(unchanged, !agreedMinimized, now);
        }

        internal void Failed(long now)
        {
            posted = false;
            retryAt = now + 500;
        }

        private Change Begin(PairedWindow target, bool minimized, long now)
        {
            pending = new Change(target, minimized);
            started = now;
            posted = true;
            return pending;
        }
    }

    internal sealed class GameWindow
    {
        internal static readonly Size ExpectedClient = new Size(1920, 1080);
        internal const int MinimumSideWidth = 360;
        internal const string DockLayerUnavailable = "无法将游戏窗口显示在辅助上方，已取消停靠。";
        private const int MinimumSixteenPixelUnits = 50, ToolsHeight = 250;
        private const int RestoreWithoutActivation = 4, MinimizeWithoutActivation = 7;
        private static readonly Guid VirtualDesktopClass = new Guid("AA509086-5CA9-4C25-8F95-589D3C07B48A");
        private readonly IntPtr handle;
        private readonly uint processId;
        private Rectangle original;
        private Rectangle? originalNormal, dockedNormal;
        private bool originalTopmost, setTopmost;
        private readonly object minimapCaptureLock = new object();
        private struct MinimapCropState
        {
            internal Size ClientSize;
            internal RectangleF? Candidate, Registered;
            internal int Geometry;
        }
        private MinimapCropState minimapCrop;
        internal int MinimapGeometry { get { return minimapCrop.Geometry; } }
        internal Rectangle DockedBounds { get; private set; }
        internal Rectangle WorkArea { get { return Screen.FromHandle(handle).WorkingArea; } }
        internal WindowIdentity Identity { get { return new WindowIdentity(handle, processId); } }

        private GameWindow(IntPtr window, uint pid)
        {
            handle = window;
            processId = pid;
        }

        internal static bool TryLayout(Rectangle client, Size frame, out Rectangle place, out string reason, int toolsHeight = ToolsHeight)
        {
            place = Rectangle.Empty;
            reason = null;
            int units = Math.Min(ExpectedClient.Width / 16, Math.Min(
                (client.Width - MinimumSideWidth - frame.Width) / 16,
                (client.Height - toolsHeight - frame.Height) / 9));
            if (units < MinimumSixteenPixelUnits)
            {
                reason = string.Format("请扩大辅助窗口以停靠游戏，当前可用空间 {0}×{1}。", client.Width, client.Height);
                return false;
            }
            int width = units * 16 + frame.Width, height = units * 9 + frame.Height;
            place = new Rectangle(client.Right - width, client.Bottom - height, width, height);
            return true;
        }

        internal static bool AllowDiscovery = true;

        internal static GameWindow Find(out string message)
        {
            message = "找不到 AzurPromilia 可见窗口。先打开游戏并进入 16:9 窗口模式。";
            if (!AllowDiscovery) return null;
            var candidates = new List<GameWindow>();
            foreach (Process process in Process.GetProcessesByName("AzurPromilia"))
                using (process)
                {
                    IntPtr window = process.MainWindowHandle;
                    if (window == IntPtr.Zero) continue;
                    var candidate = new GameWindow(window, (uint)process.Id);
                    Rectangle outer, client;
                    bool minimized;
                    if (candidate.TryRead(out outer, out client, out message) ||
                        (candidate.TryGetMinimized(out minimized) && minimized && Native.IsWindowVisible(window)))
                        candidates.Add(candidate);
                }
            if (candidates.Count == 0) return null;
            if (candidates.Count > 1) { message = "检测到多个符合尺寸的游戏窗口，请只保留一个。"; return null; }
            bool activeGameMinimized;
            message = candidates[0].TryGetMinimized(out activeGameMinimized) && activeGameMinimized
                ? "已找到最小化的游戏窗口。" : "游戏已连接。";
            return candidates[0];
        }

        internal string Dock(Rectangle appClient, int toolsHeight = ToolsHeight)
        {
            Rectangle outer, client, target;
            string reason;
            Rectangle available = Rectangle.Intersect(appClient, WorkArea);
            if (!TryRead(out outer, out client, out reason))
            {
                Restore();
                return reason;
            }
            var frame = new Size(outer.Width - client.Width, outer.Height - client.Height);
            if (!TryLayout(available, frame, out target, out reason, toolsHeight) &&
                (toolsHeight == ToolsHeight || !TryLayout(available, frame, out target, out reason)))
            {
                Restore();
                return reason;
            }
            if (DockedBounds == target && outer == target) return FinishDock(client.Size);
            bool wasDocked = IsDocked();
            if (!wasDocked)
            {
                Lower();
                original = outer;
                originalTopmost = IsTopmost();
                Native.Placement placement;
                originalNormal = TryPlacement(out placement) ? placement.Normal.Bounds : (Rectangle?)null;
            }
            bool changedBounds = outer != target && SetBounds(target);
            if ((outer == target || changedBounds) &&
                TryRead(out outer, out client, out reason) && outer == target)
            {
                DockedBounds = target;
                Native.Placement placement;
                dockedNormal = TryPlacement(out placement) ? placement.Normal.Bounds : (Rectangle?)null;
                return FinishDock(client.Size);
            }
            bool restored = !changedBounds || SetBounds(original);
            Restore();
            return restored ? "当前无法停靠，已保留独立游戏窗口。" : "游戏窗口拒绝调整，请在游戏设置中恢复窗口大小。";
        }

        private static string DockStatus(Size size)
        {
            return string.Format("游戏已停靠 · {0}×{1}", size.Width, size.Height);
        }

        private string FinishDock(Size clientSize)
        {
            if (KeepDockVisible()) return DockStatus(clientSize);
            Restore();
            return DockLayerUnavailable;
        }

        private bool OwnsWindow()
        {
            uint pid;
            return Native.GetWindowThreadProcessId(handle, out pid) != 0 && pid == processId;
        }

        internal bool TryGetMinimized(out bool minimized)
        {
            minimized = Native.IsIconic(handle);
            return OwnsWindow();
        }

        internal bool SetMinimized(bool minimized)
        {
            return OwnsWindow() && Native.IsWindowVisible(handle) && SetMinimized(handle, minimized);
        }

        internal static bool SetMinimized(IntPtr window, bool minimized)
        {
            return Native.ShowWindowAsync(window, minimized ? MinimizeWithoutActivation : RestoreWithoutActivation);
        }

        internal static bool IsForegroundWindow(IntPtr window) { return Native.GetForegroundWindow() == window; }
        internal bool IsForeground { get { return IsForegroundWindow(handle) && OwnsWindow(); } }

        internal Rectangle ActivateForAccountAction()
        {
            Rectangle outer, client;
            string reason;
            if (!TryRead(out outer, out client, out reason)) throw new InvalidOperationException(reason);
            if (!IsForeground) Native.SetForegroundWindow(handle);
            return client;
        }

        internal void RequireAccountWindow(Rectangle expectedClient)
        {
            Rectangle outer, client;
            string reason;
            if (!TryRead(out outer, out client, out reason)) throw new InvalidOperationException(reason);
            if (!IsForeground) throw new InvalidOperationException("游戏已失去焦点，本轮操作已停止。");
            if (client != expectedClient) throw new InvalidOperationException("游戏窗口位置已变化，请重新开始本轮操作。");
        }

        internal void SendAccountKey(Rectangle expectedClient, Keys key)
        {
            RequireAccountWindow(expectedClient);
            var down = new Native.Input { Type = 1 };
            down.Data.Key.ScanCode = (ushort)Native.MapVirtualKey((uint)key, 0);
            down.Data.Key.Flags = 8;
            var up = down;
            up.Data.Key.Flags = 10;
            int size = Marshal.SizeOf(typeof(Native.Input));
            if (down.Data.Key.ScanCode == 0 || Native.SendInput(1, new[] { down }, size) != 1)
                throw new InvalidOperationException("Windows 未接收对游戏的按键。请让两个窗口以相同权限运行。");
            try { System.Threading.Thread.Sleep(85); }
            finally
            {
                if (Native.SendInput(1, new[] { up }, size) != 1 && Native.SendInput(1, new[] { up }, size) != 1)
                    throw new InvalidOperationException("Windows 未接收到游戏按键的释放。");
            }
        }

        internal void ClickAccountMenu(Rectangle expectedClient, Point target, int hoverWait = 65)
        {
            if (!new Rectangle(Point.Empty, ExpectedClient).Contains(target))
                throw new ArgumentOutOfRangeException("target");
            Point screen = AccountScreenPoint(expectedClient, target);
            Point absolute = AccountMousePosition(screen, SystemInformation.VirtualScreen);
            RequireClickableAccountPoint(expectedClient, screen);
            Native.Input move = AccountPointerMove(absolute);
            int size = Marshal.SizeOf(typeof(Native.Input));
            if (Native.SendInput(1, new[] { move }, size) != 1)
                throw new InvalidOperationException("Windows 未接收对游戏的鼠标移动。请让两个窗口以相同权限运行。");
            // 部分游戏控件要在上一帧先收到鼠标悬停。
            System.Threading.Thread.Sleep(hoverWait);
            RequireClickableAccountPoint(expectedClient, screen);
            var down = new Native.Input();
            down.Data.Mouse.Flags = 2;
            var up = down;
            up.Data.Mouse.Flags = 4;
            // 一次送入定位和点按，避免两次发送间的指针移动改变目标。
            uint written = Native.SendInput(3, new[] { move, down, up }, size);
            if (written == 2) Native.SendInput(1, new[] { up }, size);
            if (written != 3) throw new InvalidOperationException("Windows 未接收对游戏的点击。请让两个窗口以相同权限运行。");
        }

        internal const int CatalogWheelGroup = 6;

        internal void ScrollAccountCatalog(Rectangle expectedClient, int notches)
        {
            if (notches == 0 || notches < -CatalogWheelGroup || notches > CatalogWheelGroup)
                throw new ArgumentOutOfRangeException("notches");
            Point screen = AccountScreenPoint(expectedClient, new Point(1412, 940));
            Point absolute = AccountMousePosition(screen, SystemInformation.VirtualScreen);
            RequireClickableAccountPoint(expectedClient, screen);
            var wheel = new Native.Input();
            wheel.Data.Mouse.Flags = 0x0800;
            wheel.Data.Mouse.Data = unchecked((uint)(120 * Math.Sign(notches)));
            var input = new Native.Input[Math.Abs(notches) + 1];
            input[0] = AccountPointerMove(absolute);
            for (int i = 1; i < input.Length; i++) input[i] = wheel;
            int size = Marshal.SizeOf(typeof(Native.Input));
            if (Native.SendInput((uint)input.Length, input, size) != input.Length)
                throw new InvalidOperationException("Windows 未接收图鉴的滚轮输入。");
        }

        internal static Point AccountScreenPoint(Rectangle client, Point reference)
        {
            return new Point(client.Left + reference.X * client.Width / ExpectedClient.Width,
                client.Top + reference.Y * client.Height / ExpectedClient.Height);
        }

        private static Native.Input AccountPointerMove(Point absolute)
        {
            var move = new Native.Input();
            move.Data.Mouse.X = absolute.X;
            move.Data.Mouse.Y = absolute.Y;
            move.Data.Mouse.Flags = 0x0001 | 0x2000 | 0x4000 | 0x8000;
            return move;
        }

        private void RequireClickableAccountPoint(Rectangle expectedClient, Point screen)
        {
            RequireAccountWindow(expectedClient);
            if (!OwnsPoint(new Native.Position { X = screen.X, Y = screen.Y }))
                throw new AccountPointOccludedException();
            Native.Rect clip;
            if (!Native.GetClipCursor(out clip) || !clip.Bounds.Contains(screen))
                throw new InvalidOperationException("游戏当前限制了鼠标的移动范围，请返回图鉴后重新开始。");
        }

        internal static Point AccountMousePosition(Point screen, Rectangle desktop)
        {
            if (!desktop.Contains(screen) || desktop.Width > 65536 || desktop.Height > 65536)
                throw new InvalidOperationException("游戏按钮超出可点击的桌面区域。");
            return new Point(
                (int)(((long)(screen.X - desktop.Left) * 65536 + desktop.Width - 1) / desktop.Width),
                (int)(((long)(screen.Y - desktop.Top) * 65536 + desktop.Height - 1) / desktop.Height));
        }

        internal static bool ScanStopPressed { get { return (Native.GetAsyncKeyState((int)Keys.F8) & 0x8000) != 0; } }

        private bool OwnsPoint(Native.Position point)
        {
            IntPtr hit = Native.WindowFromPoint(point);
            return hit == handle || (hit != IntPtr.Zero && Native.GetAncestor(hit, 2) == handle);
        }

        internal void BringCompanionForward(IntPtr companion)
        {
            if (!IsForeground) return;
            const uint noActivation = 0x0001 | 0x0002 | 0x0010 | 0x0200;
            // 停靠时游戏处于置顶组，辅助只在普通窗口组内前移。
            IntPtr after = DockedBounds.IsEmpty && !IsTopmost() ? handle : IntPtr.Zero;
            Native.SetWindowPos(companion, after, 0, 0, 0, 0, noActivation);
        }

        internal bool Available(out string reason)
        {
            Rectangle outer, client;
            return TryRead(out outer, out client, out reason);
        }

        internal bool SharesDesktop(IntPtr companion)
        {
            IVirtualDesktopManager manager = OpenVirtualDesktops();
            if (manager == null) return true;
            try
            {
                bool gameOnCurrent, mapOnCurrent;
                if (manager.IsWindowOnCurrentVirtualDesktop(handle, out gameOnCurrent) == 0 && gameOnCurrent &&
                    manager.IsWindowOnCurrentVirtualDesktop(companion, out mapOnCurrent) == 0 && mapOnCurrent) return true;
                Guid gameDesktop, mapDesktop;
                if (manager.GetWindowDesktopId(handle, out gameDesktop) != 0 || gameDesktop == Guid.Empty ||
                    manager.GetWindowDesktopId(companion, out mapDesktop) != 0 || mapDesktop == Guid.Empty) return true;
                return gameDesktop == mapDesktop;
            }
            finally { Marshal.ReleaseComObject(manager); }
        }

        internal bool MoveCompanionToGameDesktop(IntPtr companion)
        {
            if (!OwnsWindow()) return false;
            uint owner;
            if (Native.GetWindowThreadProcessId(companion, out owner) == 0) return false;
            using (Process current = Process.GetCurrentProcess())
                if (owner != (uint)current.Id) return false;
            IVirtualDesktopManager manager = OpenVirtualDesktops();
            if (manager == null) return false;
            try
            {
                Guid target;
                return manager.GetWindowDesktopId(handle, out target) == 0 && target != Guid.Empty &&
                    manager.MoveWindowToDesktop(companion, ref target) == 0;
            }
            finally { Marshal.ReleaseComObject(manager); }
        }

        private static IVirtualDesktopManager OpenVirtualDesktops()
        {
            try { return Activator.CreateInstance(Type.GetTypeFromCLSID(VirtualDesktopClass)) as IVirtualDesktopManager; }
            catch (COMException) { return null; }
        }

        [ComImport, Guid("A5CD92FF-29BE-454C-8D04-D82879FB3F1B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IVirtualDesktopManager
        {
            [PreserveSig] int IsWindowOnCurrentVirtualDesktop(IntPtr window, [MarshalAs(UnmanagedType.Bool)] out bool current);
            [PreserveSig] int GetWindowDesktopId(IntPtr window, out Guid desktop);
            [PreserveSig] int MoveWindowToDesktop(IntPtr window, ref Guid desktop);
        }

        internal bool IsDocked()
        {
            if (DockedBounds.IsEmpty) return false;
            Rectangle outer, client;
            string reason;
            return TryRead(out outer, out client, out reason) && outer == DockedBounds;
        }

        private bool TryRead(out Rectangle outer, out Rectangle client, out string reason)
        {
            outer = client = Rectangle.Empty;
            reason = "游戏窗口已关闭或隐藏，请重新连接。";
            if (!OwnsWindow() || !Native.IsWindowVisible(handle)) return false;
            reason = "请还原 16:9 游戏窗口。";
            if (Native.IsIconic(handle) || Native.IsZoomed(handle) || !ReadBounds(handle, out outer, out client)) return false;
            if (client.Width >= MinimumSixteenPixelUnits * 16 && client.Height >= MinimumSixteenPixelUnits * 9 &&
                Math.Abs(client.Width * 9 - client.Height * 16) <= 16 && outer.Contains(client)) { reason = null; return true; }
            reason = string.Format("游戏客户区为 {0}×{1}，请使用至少 800×450 的 16:9 窗口模式。", client.Width, client.Height);
            return false;
        }

        internal void Restore()
        {
            if (IsDocked() && original != DockedBounds) SetBounds(original);
            else if (!DockedBounds.IsEmpty && originalNormal.HasValue && dockedNormal.HasValue && originalNormal != dockedNormal &&
                OwnsWindow() && Native.IsIconic(handle))
            {
                Native.Placement placement;
                if (TryPlacement(out placement) && placement.Normal.Bounds == dockedNormal.Value)
                {
                    placement.Flags |= 4; // WPF_ASYNCWINDOWPLACEMENT
                    placement.Show = MinimizeWithoutActivation;
                    placement.Normal = new Native.Rect(originalNormal.Value);
                    Native.SetWindowPlacement(handle, ref placement);
                }
            }
            DockedBounds = Rectangle.Empty;
            originalNormal = dockedNormal = null;
            Lower();
        }

        private bool TryPlacement(out Native.Placement placement)
        {
            placement = new Native.Placement { Length = (uint)Marshal.SizeOf(typeof(Native.Placement)) };
            return Native.GetWindowPlacement(handle, ref placement);
        }

        internal bool KeepDockVisible()
        {
            if (!OwnsWindow()) return false;
            if (IsTopmost()) return true;
            if (!SetTopmost(true)) return false;
            if (!originalTopmost) setTopmost = true;
            return IsTopmost();
        }

        private void Lower()
        {
            if (!setTopmost) return;
            if (!OwnsWindow() || !IsTopmost() || SetTopmost(false)) setTopmost = false;
        }

        private bool IsTopmost() { return (Native.GetWindowLongPtr(handle, -20).ToInt64() & 8) != 0; }

        private bool SetTopmost(bool top)
        {
            if (!Responsive()) return false;
            return Native.SetWindowPos(handle, new IntPtr(top ? -1 : -2), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0200);
        }

        private bool Responsive()
        {
            IntPtr ignored;
            return Native.SendMessageTimeout(handle, 0, IntPtr.Zero, IntPtr.Zero, 3, 180, out ignored) != IntPtr.Zero;
        }

        private bool SetBounds(Rectangle bounds)
        {
            if (!OwnsWindow() || !Responsive()) return false;
            return Native.SetWindowPos(handle, IntPtr.Zero, bounds.X, bounds.Y, bounds.Width, bounds.Height, 0x0004 | 0x0010 | 0x0200);
        }

        internal MiniFrame Capture(CaptureQueue.Request request, out Action acceptCrop)
        {
            Rectangle client;
            using (Bitmap visible = CaptureVisibleMinimap(out client))
            {
                if (visible != null)
                {
                    bool ringFound;
                    int geometry;
                    RectangleF crop = PrepareMinimapCrop(visible, client, false, out geometry, out acceptCrop, out ringFound, request);
                    if (ringFound)
                    {
                        var frame = new MiniFrame(ReadCrop(visible, crop), AppClock.Now, false, geometry);
                        if (frame.Usable) return frame;
                    }
                }
            }
            using (Bitmap full = CaptureWindow(out client))
            {
                bool loading = IsLoadingScreen(full, client);
                int geometry;
                RectangleF crop = PrepareMinimapCrop(full, client, loading, out geometry, out acceptCrop, request);
                return new MiniFrame(ReadCrop(full, crop), AppClock.Now, loading, geometry);
            }
        }

        private Bitmap CaptureVisibleMinimap(out Rectangle client)
        {
            client = Rectangle.Empty;
            Rectangle outer, onScreen;
            string reason;
            if (!IsForeground || !TryRead(out outer, out onScreen, out reason)) return null;
            var bounds = new Rectangle(onScreen.Location, new Size((int)Math.Ceiling(.22 * onScreen.Width),
                (int)Math.Ceiling(.35 * onScreen.Height)));
            if (!Screen.FromRectangle(bounds).Bounds.Contains(bounds) || !OwnsMinimapScreenBounds(bounds)) return null;
            var image = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format24bppRgb);
            bool captured = false;
            try
            {
                using (Graphics graphics = Graphics.FromImage(image))
                    graphics.CopyFromScreen(bounds.Location, Point.Empty, bounds.Size);
                Rectangle checkedOuter, checkedClient;
                captured = IsForeground && TryRead(out checkedOuter, out checkedClient, out reason) &&
                    checkedClient == onScreen && OwnsMinimapScreenBounds(bounds);
                if (!captured) return null;
                client = new Rectangle(Point.Empty, onScreen.Size);
                return image;
            }
            catch (System.ComponentModel.Win32Exception) { return null; }
            finally { if (!captured) image.Dispose(); }
        }

        private bool OwnsMinimapScreenBounds(Rectangle bounds)
        {
            return OwnsPoint(new Native.Position { X = bounds.Left, Y = bounds.Top }) &&
                OwnsPoint(new Native.Position { X = bounds.Right - 1, Y = bounds.Top }) &&
                OwnsPoint(new Native.Position { X = bounds.Left, Y = bounds.Bottom - 1 }) &&
                OwnsPoint(new Native.Position { X = bounds.Right - 1, Y = bounds.Bottom - 1 }) &&
                OwnsPoint(new Native.Position { X = bounds.Left + bounds.Width / 2, Y = bounds.Top + bounds.Height / 2 });
        }

        private const int MinimapProbeSize = 224;
        private const float MinimapRadius = MiniFrame.Size / 2f;
        private static readonly PointF[] RingDirections = CreateRingDirections();

        internal RectangleF PrepareMinimapCrop(Bitmap full, Rectangle client, bool loading, out int geometry,
            out Action accept, CaptureQueue.Request request = null)
        {
            bool ringFound;
            return PrepareMinimapCrop(full, client, loading, out geometry, out accept, out ringFound, request);
        }

        private RectangleF PrepareMinimapCrop(Bitmap full, Rectangle client, bool loading, out int geometry,
            out Action accept, out bool ringFound, CaptureQueue.Request request)
        {
            MinimapCropState proposal;
            lock (minimapCaptureLock) proposal = minimapCrop;
            ringFound = false;
            RectangleF crop = request == null || request.CanSample
                ? MeasureMinimapCrop(full, client, loading, ref proposal, out ringFound) : MinimapCrop(full, client, false);
            geometry = proposal.Geometry;
            // 只在队列接纳完整画面后提交测量，超时结果不得影响后续截图。
            accept = () => { lock (minimapCaptureLock) minimapCrop = proposal; };
            return crop;
        }

        private static RectangleF MeasureMinimapCrop(Bitmap full, Rectangle client, bool loading, ref MinimapCropState state,
            out bool ringFound)
        {
            RectangleF prior = MinimapCrop(full, client, false);
            bool reset = loading || client.Size != state.ClientSize;
            if (reset)
            {
                state.ClientSize = client.Size;
                if (state.Registered.HasValue) state.Geometry++;
                state.Registered = state.Candidate = null;
            }
            ringFound = false;
            if (loading) return prior;
            if (state.Registered.HasValue)
            {
                RectangleF registered = state.Registered.Value;
                registered.Offset(client.X, client.Y);
                RefineMinimapCircle(full, client, registered, out ringFound, checkOnly: true);
                if (ringFound)
                {
                    state.Candidate = null;
                    return registered;
                }
            }
            RectangleF measured = MinimapCrop(full, client, true, out ringFound);
            RectangleF relative = measured;
            relative.Offset(-client.X, -client.Y);
            bool changed = ringFound && (state.Registered.HasValue
                ? !SimilarMinimapCrops(relative, state.Registered.Value, prior)
                : measured != prior);
            if (changed && state.Candidate.HasValue && SimilarMinimapCrops(relative, state.Candidate.Value, prior))
            {
                state.Registered = measured == prior ? (RectangleF?)null : relative;
                state.Candidate = null;
                state.Geometry++;
            }
            else state.Candidate = changed ? relative : (RectangleF?)null;
            if (!state.Registered.HasValue) return prior;
            RectangleF crop = state.Registered.Value;
            crop.Offset(client.X, client.Y);
            return crop;
        }

        private static bool SimilarMinimapCrops(RectangleF first, RectangleF second, RectangleF prior)
        {
            float toleranceX = 2.05f * prior.Width / MiniFrame.Size, toleranceY = 2.05f * prior.Height / MiniFrame.Size;
            return Math.Abs(first.Left + first.Width / 2 - second.Left - second.Width / 2) <= toleranceX &&
                Math.Abs(first.Top + first.Height / 2 - second.Top - second.Height / 2) <= toleranceY &&
                Math.Abs(first.Width - second.Width) <= 2 * toleranceX;
        }

        internal static RectangleF MinimapCrop(Bitmap full, Rectangle client, bool refine)
        {
            bool ringFound;
            return MinimapCrop(full, client, refine, out ringFound);
        }

        private static RectangleF MinimapCrop(Bitmap full, Rectangle client, bool refine, out bool ringFound)
        {
            ringFound = false;
            var prior = RectangleF.FromLTRB(client.X + client.Width * 54f / 1920, client.Y + client.Height * 31f / 1080,
                client.X + client.Width * 240f / 1920, client.Y + client.Height * 217f / 1080);
            if (!refine || Math.Abs(prior.Width / prior.Height - 1) > .05) return prior;
            RectangleF measured = RefineMinimapCircle(full, client, prior, out ringFound);
            if (ringFound) return measured;

            // 当前游戏也有圆心更靠右下、相对更大的 HUD 布局。只有亮环通过校验时才使用。
            float radius = .107f * client.Height;
            var largerHud = new RectangleF(client.X + .170f * client.Height - radius,
                client.Y + .152f * client.Height - radius, 2 * radius, 2 * radius);
            measured = RefineMinimapCircle(full, client, largerHud, out ringFound);
            return ringFound ? measured : prior;
        }

        private static RectangleF RefineMinimapCircle(Bitmap full, Rectangle client, RectangleF prior, out bool ringFound,
            bool checkOnly = false)
        {
            ringFound = false;
            float scaleX = prior.Width / MiniFrame.Size, scaleY = prior.Height / MiniFrame.Size;
            float centerX = prior.Left + prior.Width / 2, centerY = prior.Top + prior.Height / 2;
            var probe = new RectangleF(centerX - MinimapProbeSize * scaleX / 2, centerY - MinimapProbeSize * scaleY / 2,
                MinimapProbeSize * scaleX, MinimapProbeSize * scaleY);
            if (!((RectangleF)client).Contains(probe) || !((RectangleF)new Rectangle(Point.Empty, full.Size)).Contains(probe)) return prior;
            byte[] gray = Pixels.Gray(ReadCrop(full, probe, MinimapProbeSize, InterpolationMode.Bilinear));

            // 只搜索先验附近的亮环，避免将场景中的圆形物体当作小地图。
            int bestX = 0, bestY = 0, bestRadius = 0;
            double centeredScore = RingScore(gray, 0, 0, 0);
            if (checkOnly)
            {
                ulong ignore;
                ringFound = centeredScore >= 8 && MiniFrame.HasTerrain(gray, MinimapProbeSize, out ignore);
                return prior;
            }
            double best = Math.Max(6, centeredScore + 1.5);
            for (int dy = -6; dy <= 6; dy += 2)
                for (int dx = -6; dx <= 6; dx += 2)
                    for (int dr = -4; dr <= 4; dr += 2)
                    {
                        double score = RingScore(gray, dx, dy, dr) - .12 * (Math.Abs(dx) + Math.Abs(dy) + Math.Abs(dr));
                        if (score <= best) continue;
                        best = score;
                        bestX = dx; bestY = dy; bestRadius = dr;
                    }
            bool adjusted = bestX != 0 || bestY != 0 || bestRadius != 0;
            if (!adjusted && centeredScore < 6) return prior;
            ulong unusedHash;
            if (!MiniFrame.HasTerrain(gray, MinimapProbeSize, out unusedHash)) return prior;
            ringFound = true;
            if (!adjusted) return prior;
            float radius = MinimapRadius + bestRadius;
            return new RectangleF(centerX + (bestX - radius) * scaleX, centerY + (bestY - radius) * scaleY,
                2 * radius * scaleX, 2 * radius * scaleY);
        }

        private static PointF[] CreateRingDirections()
        {
            var directions = new PointF[64];
            for (int i = 0; i < directions.Length; i++)
            {
                double angle = (i + .5) * 2 * Math.PI / directions.Length;
                directions[i] = new PointF((float)Math.Cos(angle), (float)Math.Sin(angle));
            }
            return directions;
        }

        private static double RingScore(byte[] gray, int dx, int dy, int dr)
        {
            const float center = (MinimapProbeSize - 1) / 2f;
            float x = center + dx, y = center + dy, radius = MinimapRadius + dr;
            int covered = 0, quadrant = 0, strength = 0;
            for (int i = 0; i < RingDirections.Length; i++)
            {
                PointF ray = RingDirections[i];
                int peak = Math.Max(RingPixel(gray, x, y, ray, radius - 1), RingPixel(gray, x, y, ray, radius));
                int contrast = 2 * peak - RingPixel(gray, x, y, ray, radius - 4) - RingPixel(gray, x, y, ray, radius + 3);
                strength += Math.Max(-16, Math.Min(36, contrast));
                if (contrast >= 8) quadrant++;
                if (i % 16 != 15) continue;
                if (quadrant >= 8) covered++;
                quadrant = 0;
            }
            return covered >= 3 ? strength / (2.0 * RingDirections.Length) : 0;
        }

        private static int RingPixel(byte[] gray, float x, float y, PointF direction, float radius)
        {
            int column = (int)(x + direction.X * radius + .5f);
            int row = (int)(y + direction.Y * radius + .5f);
            return gray[row * MinimapProbeSize + column];
        }

        internal static bool IsLoadingScreen(Bitmap image, Rectangle client)
        {
            // 加载插图下沿约在客户区的 3/4 处，下面是贯穿画面的浅色提示栏。
            const int columns = 16, rows = 5;
            int above = client.Top + client.Height * 73 / 100;
            int paleColumns = 0, edges = 0;
            for (int i = 0; i < columns; i++)
            {
                int x = client.Left + client.Width * (2 * i + 1) / (2 * columns);
                int paleRows = 0, light = 0;
                for (int row = 0; row < rows; row++)
                {
                    int y = client.Top + client.Height * (77 + row * 5) / 100;
                    int brightness = PaleBrightness(image.GetPixel(x, y));
                    if (brightness == 0) continue;
                    paleRows++;
                    light += brightness;
                }
                if (paleRows < 4) continue;
                paleColumns++;
                Color upper = image.GetPixel(x, above);
                if (light / paleRows - (upper.R + upper.G + upper.B) / 3 >= 25) edges++;
            }
            return paleColumns >= 14 && edges >= 11;
        }

        private static int PaleBrightness(Color color)
        {
            int low = Math.Min(color.R, Math.Min(color.G, color.B));
            int high = Math.Max(color.R, Math.Max(color.G, color.B));
            return low >= 200 && high - low <= 30 ? low : 0;
        }

        internal Bitmap CaptureVisibleClientForReward()
        {
            Rectangle outer, client;
            string reason;
            if (!IsForeground || !TryRead(out outer, out client, out reason) ||
                !Screen.FromRectangle(client).Bounds.Contains(client) || !OwnsMinimapScreenBounds(client)) return null;
            var image = new Bitmap(client.Width, client.Height, PixelFormat.Format24bppRgb);
            bool captured = false;
            try
            {
                using (Graphics graphics = Graphics.FromImage(image))
                    graphics.CopyFromScreen(client.Location, Point.Empty, client.Size);
                Rectangle checkedClient;
                captured = IsForeground && TryRead(out outer, out checkedClient, out reason) &&
                    checkedClient == client && OwnsMinimapScreenBounds(client);
                return captured ? image : null;
            }
            catch (System.ComponentModel.Win32Exception) { return null; }
            finally { if (!captured) image.Dispose(); }
        }

        internal Bitmap CaptureClient()
        {
            Rectangle client;
            using (Bitmap full = CaptureWindow(out client))
            {
                if (client.Size == ExpectedClient) return full.Clone(client, PixelFormat.Format24bppRgb);
                var normalized = new Bitmap(ExpectedClient.Width, ExpectedClient.Height, PixelFormat.Format24bppRgb);
                try
                {
                    using (Graphics target = Graphics.FromImage(normalized))
                    {
                        target.InterpolationMode = InterpolationMode.HighQualityBicubic;
                        target.DrawImage(full, new Rectangle(Point.Empty, ExpectedClient), client, GraphicsUnit.Pixel);
                    }
                    return normalized;
                }
                catch
                {
                    normalized.Dispose();
                    throw;
                }
            }
        }

        private Bitmap CaptureWindow(out Rectangle client)
        {
            Rectangle outer, clientOnScreen;
            string reason;
            if (!TryRead(out outer, out clientOnScreen, out reason)) throw new InvalidOperationException(reason);
            if (!Responsive()) throw new InvalidOperationException("游戏窗口暂时无响应，等待新画面。");
            var full = new Bitmap(outer.Width, outer.Height, PixelFormat.Format24bppRgb);
            try
            {
                using (Graphics graphics = Graphics.FromImage(full))
                {
                    IntPtr dc = graphics.GetHdc();
                    try
                    {
                        if (!Native.PrintWindow(handle, dc, 2)) throw new InvalidOperationException("暂时读取不到游戏画面。");
                    }
                    finally { graphics.ReleaseHdc(dc); }
                }
                Rectangle currentOuter, currentClient;
                if (!TryRead(out currentOuter, out currentClient, out reason) || currentOuter != outer || currentClient != clientOnScreen)
                    throw new InvalidOperationException("截取时游戏窗口已变动，等待新画面。");
                client = new Rectangle(clientOnScreen.X - outer.X, clientOnScreen.Y - outer.Y, clientOnScreen.Width, clientOnScreen.Height);
                return full;
            }
            catch
            {
                full.Dispose();
                throw;
            }
        }

        internal static byte[] ReadCrop(Bitmap full, RectangleF crop)
        {
            return ReadCrop(full, crop, MiniFrame.Size, InterpolationMode.NearestNeighbor);
        }

        private static byte[] ReadCrop(Bitmap full, RectangleF crop, int size, InterpolationMode interpolation)
        {
            using (var bitmap = new Bitmap(size, size, PixelFormat.Format24bppRgb))
            {
                using (Graphics target = Graphics.FromImage(bitmap))
                {
                    target.InterpolationMode = interpolation;
                    target.PixelOffsetMode = PixelOffsetMode.Half;
                    target.DrawImage(full, new Rectangle(0, 0, bitmap.Width, bitmap.Height), crop, GraphicsUnit.Pixel);
                }
                return Pixels.ReadBgr(bitmap);
            }
        }

        private static bool ReadBounds(IntPtr window, out Rectangle outer, out Rectangle client)
        {
            outer = client = Rectangle.Empty;
            Native.Rect a, b;
            Native.Position start = new Native.Position();
            if (!Native.GetWindowRect(window, out a) || !Native.GetClientRect(window, out b) || !Native.ClientToScreen(window, ref start)) return false;
            outer = Rectangle.FromLTRB(a.Left, a.Top, a.Right, a.Bottom);
            client = new Rectangle(start.X, start.Y, b.Right - b.Left, b.Bottom - b.Top);
            return true;
        }

        private static class Native
        {
            [StructLayout(LayoutKind.Sequential)] internal struct Rect
            {
                internal int Left, Top, Right, Bottom;
                internal Rect(Rectangle bounds) { Left = bounds.Left; Top = bounds.Top; Right = bounds.Right; Bottom = bounds.Bottom; }
                internal Rectangle Bounds { get { return Rectangle.FromLTRB(Left, Top, Right, Bottom); } }
            }
            [StructLayout(LayoutKind.Sequential)] internal struct Position { internal int X, Y; }
            [StructLayout(LayoutKind.Sequential)] internal struct KeyInput
            {
                internal ushort VirtualKey, ScanCode;
                internal uint Flags, Time;
                internal UIntPtr Extra;
            }
            [StructLayout(LayoutKind.Sequential)] internal struct MouseInput
            {
                internal int X, Y;
                internal uint Data, Flags, Time;
                internal UIntPtr Extra;
            }
            [StructLayout(LayoutKind.Explicit)] internal struct InputData
            {
                [FieldOffset(0)] internal KeyInput Key;
                [FieldOffset(0)] internal MouseInput Mouse;
            }
            [StructLayout(LayoutKind.Sequential)] internal struct Input
            {
                internal uint Type;
                internal InputData Data;
            }
            [StructLayout(LayoutKind.Sequential)] internal struct Placement
            {
                internal uint Length, Flags, Show;
                internal Position Min, Max;
                internal Rect Normal;
            }
            [DllImport("user32.dll")] internal static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
            [DllImport("user32.dll")] internal static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
            [DllImport("user32.dll")] internal static extern bool ClientToScreen(IntPtr hwnd, ref Position point);
            [DllImport("user32.dll")] internal static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
            [DllImport("user32.dll")] internal static extern bool IsWindowVisible(IntPtr hwnd);
            [DllImport("user32.dll")] internal static extern bool IsIconic(IntPtr hwnd);
            [DllImport("user32.dll")] internal static extern bool IsZoomed(IntPtr hwnd);
            [DllImport("user32.dll")] internal static extern IntPtr GetForegroundWindow();
            [DllImport("user32.dll")] internal static extern bool SetForegroundWindow(IntPtr hwnd);
            [DllImport("user32.dll")] internal static extern IntPtr WindowFromPoint(Position point);
            [DllImport("user32.dll")] internal static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
            [DllImport("user32.dll")] internal static extern bool GetClipCursor(out Rect bounds);
            [DllImport("user32.dll")] internal static extern short GetAsyncKeyState(int key);
            [DllImport("user32.dll")] internal static extern uint SendInput(uint count, Input[] inputs, int size);
            [DllImport("user32.dll")] internal static extern uint MapVirtualKey(uint code, uint map);
            [DllImport("user32.dll")] internal static extern bool GetWindowPlacement(IntPtr hwnd, ref Placement placement);
            [DllImport("user32.dll")] internal static extern bool SetWindowPlacement(IntPtr hwnd, ref Placement placement);
            [DllImport("user32.dll")] internal static extern bool ShowWindowAsync(IntPtr hwnd, int command);
            [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] internal static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);
            [DllImport("user32.dll")] internal static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int cx, int cy, uint flags);
            [DllImport("user32.dll")] internal static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam, uint flags, uint timeout, out IntPtr result);
            [DllImport("user32.dll")] internal static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
        }
    }
}
