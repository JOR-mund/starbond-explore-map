using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Linq;
using System.Net;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace StarbondMap
{
    internal static class Theme
    {
        internal static readonly Color Canvas = Color.FromArgb(15, 25, 34);
        internal static readonly Color Panel = Color.FromArgb(22, 37, 48);
        internal static readonly Color Control = Color.FromArgb(32, 57, 69);
        internal static readonly Color Border = Color.FromArgb(50, 75, 87);
        internal static readonly Color Text = Color.FromArgb(232, 243, 240);
        internal static readonly Color Muted = Color.FromArgb(169, 198, 197);
        internal static readonly Color Mint = Color.FromArgb(128, 235, 190);
        internal static readonly Color Gold = Color.FromArgb(253, 212, 121);

        internal static readonly Color Mist = Color.FromArgb(228, 239, 240);
        internal static readonly Color Paper = Color.FromArgb(251, 248, 240);
        internal static readonly Color Cream = Color.FromArgb(247, 242, 229);
        internal static readonly Color Ink = Color.FromArgb(28, 60, 74);
        internal static readonly Color SoftInk = Color.FromArgb(66, 90, 101);
        internal static readonly Color Teal = Color.FromArgb(23, 75, 91);
        internal static readonly Color PaleTeal = Color.FromArgb(225, 241, 241);
        internal static readonly Color Line = Color.FromArgb(183, 204, 209);
        internal static readonly Color Brass = Color.FromArgb(186, 161, 112);
        internal static readonly Color DisabledFill = Color.FromArgb(239, 239, 233);
        internal static readonly Color DisabledInk = Color.FromArgb(96, 109, 112);
        internal static readonly Font TitleFont = new Font("Microsoft YaHei UI", 15f, FontStyle.Bold);
        internal static readonly Font StrongFont = new Font("Microsoft YaHei UI", 10f, FontStyle.Bold);
        internal static readonly Font ValueFont = new Font("Microsoft YaHei UI", 17f, FontStyle.Bold);
        internal static readonly Font DetailFont = new Font("Microsoft YaHei UI", 9f);

        internal const TextFormatFlags CardText = TextFormatFlags.SingleLine | TextFormatFlags.VerticalCenter |
            TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding | TextFormatFlags.PreserveGraphicsClipping;

        internal static void PaintCard(Graphics graphics, Rectangle bounds, Color fill, Color border, float borderWidth = 1)
        {
            if (bounds.Width < 4 || bounds.Height < 4) return;
            bounds.Inflate(-1, -1);
            int curve = Math.Min(13, Math.Min(bounds.Height, bounds.Width));
            using (var shape = new GraphicsPath())
            using (var brush = new SolidBrush(fill))
            using (var pen = new Pen(border, borderWidth))
            {
                shape.AddArc(bounds.Left, bounds.Top, curve, curve, 180, 90);
                shape.AddArc(bounds.Right - curve, bounds.Top, curve, curve, 270, 90);
                shape.AddArc(bounds.Right - curve, bounds.Bottom - curve, curve, curve, 0, 90);
                shape.AddArc(bounds.Left, bounds.Bottom - curve, curve, curve, 90, 90);
                shape.CloseFigure();
                SmoothingMode previous = graphics.SmoothingMode;
                graphics.SmoothingMode = SmoothingMode.AntiAlias;
                graphics.FillPath(brush, shape);
                graphics.DrawPath(pen, shape);
                graphics.SmoothingMode = previous;
            }
        }

        internal static void DrawArtwork(Graphics graphics, Image image, Rectangle source, Rectangle bounds)
        {
            if (image == null || source.IsEmpty || bounds.Width <= 0 || bounds.Height <= 0) return;
            double scale = Math.Min(bounds.Width / (double)source.Width, bounds.Height / (double)source.Height);
            int width = Math.Max(1, (int)Math.Round(source.Width * scale));
            int height = Math.Max(1, (int)Math.Round(source.Height * scale));
            var dest = new Rectangle(bounds.Left + (bounds.Width - width) / 2, bounds.Top + (bounds.Height - height) / 2, width, height);
            graphics.DrawImage(image, dest, source, GraphicsUnit.Pixel);
        }
    }

    internal class MapButton : Button
    {
        private bool hovered, selected;
        internal bool Selected
        {
            get { return selected; }
            set
            {
                if (selected == value) return;
                selected = value;
                if (IsHandleCreated) AccessibilityNotifyClients(AccessibleEvents.StateChange, -1);
                Invalidate();
            }
        }
        internal Func<Image> Artwork { get; set; }

        protected override AccessibleObject CreateAccessibilityInstance() { return new SelectionAccessibility(this); }

        private sealed class SelectionAccessibility : ButtonBaseAccessibleObject
        {
            private readonly MapButton button;
            internal SelectionAccessibility(MapButton owner) : base(owner) { button = owner; }
            public override AccessibleStates State
            {
                get { return button.Selected ? base.State | AccessibleStates.Selected : base.State; }
            }
        }

        protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); hovered = true; Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); hovered = false; Invalidate(); }

        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(Parent == null ? Theme.Paper : Parent.BackColor);
            Color fill = !Enabled ? Theme.DisabledFill : Selected ? Theme.Teal : hovered ? Theme.PaleTeal : BackColor;
            Color ink = !Enabled ? Theme.DisabledInk : Selected ? Color.White : ForeColor;
            PaintContent(e.Graphics, fill, ink);
            if (Focused && ShowFocusCues)
                ControlPaint.DrawFocusRectangle(e.Graphics, Rectangle.Inflate(ClientRectangle, -4, -4), ink, fill);
        }

        protected virtual void PaintContent(Graphics graphics, Color fill, Color ink)
        {
            Theme.PaintCard(graphics, ClientRectangle, fill, Selected ? Theme.Brass : Theme.Line, Selected ? 2 : 1);
            Rectangle text = Rectangle.Inflate(ClientRectangle, -4, -2);
            Image artwork = Artwork == null || Height < 42 ? null : Artwork();
            if (artwork == null || Width < 110)
            {
                TextRenderer.DrawText(graphics, Text, Font, text, ink, Theme.CardText | TextFormatFlags.HorizontalCenter);
                return;
            }
            int size = Math.Min(39, Height - 12);
            var icon = new Rectangle(8, (Height - size) / 2, size, size);
            Theme.PaintCard(graphics, icon, Theme.Teal, Selected ? Theme.Brass : Theme.Line);
            Theme.DrawArtwork(graphics, artwork, new Rectangle(Point.Empty, artwork.Size), Rectangle.Inflate(icon, -4, -4));
            text.X = icon.Right + 7;
            text.Width = Math.Max(1, Width - text.X - 4);
            TextRenderer.DrawText(graphics, Text, Font, text, ink, Theme.CardText);
        }
    }

    internal sealed class EncounterFilterTile : CheckBox
    {
        internal Func<Image> Artwork { get; set; }
        internal string CountText { get; private set; }

        internal EncounterFilterTile(string name, WikiFeature kind, bool enabledByDefault = true)
        {
            Text = name;
            Tag = kind;
            Checked = enabledByDefault;
            Cursor = Cursors.Hand;
            Font = Theme.StrongFont;
            AccessibleName = name;
            Margin = new Padding(0, 0, 6, 5);
            SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            SetCount("—");
        }

        internal void SetCount(string count)
        {
            if (CountText == count) return;
            CountText = count;
            AccessibleDescription = "本机已确认 / 总数 " + count;
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics graphics = e.Graphics;
            graphics.Clear(Parent == null ? Theme.Paper : Parent.BackColor);
            Theme.PaintCard(graphics, ClientRectangle, Checked ? Theme.PaleTeal : Theme.Cream, Checked ? Theme.Teal : Theme.Line,
                Checked ? 2 : 1);
            Image artwork = Artwork == null ? null : Artwork();
            WikiFeature kind = (WikiFeature)Tag;
            bool reference = kind == WikiFeature.Reading || kind == WikiFeature.FixedChest;
            int textLeft = 8;
            if ((artwork != null || reference) && Width >= 129)
            {
                var icon = new Rectangle(8, (Height - 33) / 2, 33, 33);
                Theme.PaintCard(graphics, icon, Theme.Teal, Theme.Teal);
                if (reference) AtlasView.PaintReferenceGlyph(graphics, kind,
                    new PointF(icon.Left + icon.Width / 2f, icon.Top + icon.Height / 2f), 28);
                else Theme.DrawArtwork(graphics, artwork, new Rectangle(Point.Empty, artwork.Size), Rectangle.Inflate(icon, -4, -4));
                textLeft = icon.Right + 6;
            }
            var check = new Rectangle(Width - 24, (Height - 15) / 2, 15, 15);
            var name = new Rectangle(textLeft, 3, Math.Max(1, check.Left - textLeft - 3), Height / 2 - 1);
            var count = new Rectangle(textLeft, Height / 2, name.Width, Height / 2 - 2);
            TextRenderer.DrawText(graphics, Text, Font, name, Theme.Ink, Theme.CardText);
            TextRenderer.DrawText(graphics, CountText, Theme.StrongFont, count, Theme.Teal, Theme.CardText);
            Theme.PaintCard(graphics, check, Checked ? Theme.Teal : Color.White, Theme.Teal);
            if (Checked)
                using (var mark = new Pen(Color.White, 1.5f))
                    graphics.DrawLines(mark, new[] { new Point(check.Left + 3, check.Top + 7), new Point(check.Left + 6, check.Bottom - 4),
                        new Point(check.Right - 3, check.Top + 4) });
            if (Focused && ShowFocusCues) ControlPaint.DrawFocusRectangle(graphics, Rectangle.Inflate(ClientRectangle, -4, -4));
        }
    }

    internal sealed class ChipoCard : MapButton
    {
        private readonly string name, progress;
        private readonly Image portraits;
        private readonly Rectangle portrait;
        private readonly Color badgeColor, badgeInk;
        internal string ProgressDetails { get; set; }

        internal ChipoCard(ChipoSpecies species, string progress, Color badgeColor, Color badgeInk, Image portraits, Rectangle portrait,
            bool favorite = false)
        {
            name = (favorite ? "★ " : "") + species.Number + "  " + species.Name;
            this.progress = progress;
            this.portraits = portraits;
            this.portrait = portrait;
            this.badgeColor = badgeColor;
            this.badgeInk = badgeInk;
            Text = name;
            Tag = species;
            AccessibleName = (favorite ? "已收藏 " : "") + species.Label + " " + progress.Replace('\n', ' ');
            BackColor = Theme.Cream;
            ForeColor = Theme.Ink;
            FlatStyle = FlatStyle.Flat;
            UseVisualStyleBackColor = false;
            Cursor = Cursors.Hand;
            Margin = new Padding(0, 0, 6, 0);
        }

        protected override void PaintContent(Graphics graphics, Color fill, Color ink)
        {
            int statusHeight = Theme.DetailFont.Height * (progress.Contains("\n") ? 2 : 1) + 7;
            int bodyHeight = Math.Max(27, Height - statusHeight - 4);
            Theme.PaintCard(graphics, new Rectangle(0, 0, Width, bodyHeight), Selected ? Theme.PaleTeal : fill,
                Selected ? Theme.Teal : Theme.Brass, Selected ? 3 : 1);
            bool compact = bodyHeight < 58;
            int textLeft = compact && !portrait.IsEmpty ? 49 : 9;
            var title = new Rectangle(textLeft, compact ? 0 : 3, Width - textLeft - 8, compact ? bodyHeight : 23);
            TextRenderer.DrawText(graphics, name, Theme.StrongFont, title, Theme.Ink, Theme.CardText);
            int imageHeight = Math.Min(115, bodyHeight - 30);
            var artwork = compact ? new Rectangle(8, 4, 36, bodyHeight - 8) :
                new Rectangle(8, 26 + (bodyHeight - 30 - imageHeight) / 2, Width - 16, imageHeight);
            if (!portrait.IsEmpty)
                Theme.DrawArtwork(graphics, portraits, portrait, artwork);
            else if (!compact && artwork.Height >= Theme.DetailFont.Height)
                TextRenderer.DrawText(graphics, "暂无头像", Theme.DetailFont, artwork, Theme.SoftInk,
                    Theme.CardText | TextFormatFlags.HorizontalCenter);
            var badge = new Rectangle(0, bodyHeight + 3, Width, statusHeight);
            Theme.PaintCard(graphics, badge, badgeColor, Theme.Line);
            TextRenderer.DrawText(graphics, progress, Theme.DetailFont, Rectangle.Inflate(badge, -5, -1), badgeInk,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix |
                TextFormatFlags.EndEllipsis | TextFormatFlags.PreserveGraphicsClipping);
        }
    }

    internal sealed class MapCaption : Label
    {
        protected override void WndProc(ref Message message)
        {
            if (message.Msg == 0x84) message.Result = new IntPtr(-1); // 地图标题不拦截拖动和选点。
            else base.WndProc(ref message);
        }
    }

    internal sealed class GameDockLabel : Label
    {
        protected override void OnPaint(PaintEventArgs e)
        {
            Rectangle bounds = ClientRectangle;
            if (bounds.Width <= 0 || bounds.Height <= 0) return;
            using (var gradient = new LinearGradientBrush(bounds, Color.FromArgb(34, 62, 72), Color.FromArgb(23, 39, 53), 72))
                e.Graphics.FillRectangle(gradient, bounds);
            int center = bounds.Height / 2;
            var title = new Rectangle(14, center - 36, Math.Max(1, bounds.Width - 28), 31);
            var size = new Rectangle(title.Left, center - 1, title.Width, 22);
            var help = new Rectangle(title.Left, center + 27, title.Width, 24);
            TextFormatFlags centered = Theme.CardText | TextFormatFlags.HorizontalCenter;
            TextRenderer.DrawText(e.Graphics, "游戏窗口停靠位", Theme.TitleFont, title, Theme.Text, centered);
            TextRenderer.DrawText(e.Graphics, "16:9 自动适应", Theme.StrongFont, size, Theme.Muted, centered);
            TextRenderer.DrawText(e.Graphics, "在「地图」中选择「连接游戏」", Theme.DetailFont, help, Theme.Muted, centered);
        }
    }

    internal sealed class AtlasView : Control
    {
        private const int MotionDuration = 110;
        private const int TileAttemptLimit = 3;
        internal sealed class TileEntry
        {
            internal Bitmap Image;
            internal long Used, RetryAfter;
            internal int Attempts;
            internal bool Loading, PermanentFailure;

            internal bool CanRetry { get { return !PermanentFailure && Attempts < TileAttemptLimit; } }

            internal void ReenterViewport()
            {
                if (Image != null || PermanentFailure) return;
                Attempts = Loading ? 1 : 0;
                RetryAfter = 0;
            }

            internal void RecordFailure(bool transient, long now)
            {
                PermanentFailure = !transient;
                RetryAfter = CanRetry ? now + 6500L * Attempts : 0;
            }
        }

        private readonly Dictionary<Tile, TileEntry> tiles = new Dictionary<Tile, TileEntry>();
        private readonly System.Windows.Forms.Timer retryTiles = new System.Windows.Forms.Timer();
        private readonly System.Windows.Forms.Timer playerMotion = new System.Windows.Forms.Timer { Interval = 16 };
        private readonly Dictionary<WikiFeature, Bitmap> featureIcons = new Dictionary<WikiFeature, Bitmap>();
        private readonly CancellationTokenSource iconLoad = new CancellationTokenSource();
        private bool iconsRequested;
        private MapDefinition map;
        private MapRaster raster;
        private CancellationToken stop;
        private int loading;
        private int visibleZoom = -1;
        private Rectangle visibleTiles;
        private PointF center;
        private double zoom = 1;
        private double defaultTrackingScale;
        private bool userZoom;
        private bool expanded;
        private int dockedWidth;
        private Point dragStart;
        private PointF startCenter;
        private bool dragging, didDrag, needsZoom = true;
        private double? playerHeading, displayedHeading;
        private PointF? displayedPlayer;
        private PointF motionOrigin;
        private double headingOrigin;
        private long motionStarted, headingStarted;
        private WikiPoint anchorMarker;
        private PointF anchorMarkerPosition;
        private WikiPoint[] guideMarkers = new WikiPoint[0];
        private HashSet<string> aerialMarkers = new HashSet<string>(StringComparer.Ordinal);
        private WikiPoint guideTarget;
        private string guideSpecies;
        private Image guidePortraits;
        private Rectangle guidePortrait;
        private bool HasGuidePortrait { get { return guidePortraits != null && !guidePortrait.IsEmpty; } }
        private bool guideHabitat;
        private ExplorationArea highlightedArea;
        private bool restrictEncounterArea;
        private int? visibleEncounterKinds;
        private bool encounterBadges;
        private RectangleF markerCacheBounds;
        private WikiPoint[] markerCacheSource, markerCache;

        internal PointF? Player { get; set; }
        // 弧度，向右为 0，向下为 π/2，空值表示朝向未知。
        internal double? PlayerHeading
        {
            get { return playerHeading; }
            set { SetPlayerHeading(value, false); }
        }

        internal void SetPlayerHeading(double? heading, bool animate)
        {
            if (heading.HasValue && (double.IsNaN(heading.Value) || double.IsInfinity(heading.Value))) heading = null;
            if (playerHeading == heading && (animate || headingStarted == 0)) return;
            playerHeading = heading;
            if (animate && heading.HasValue && displayedHeading.HasValue && IsHandleCreated && Visible)
            {
                headingOrigin = displayedHeading.Value;
                headingStarted = AppClock.Now;
                playerMotion.Start();
                return;
            }
            headingStarted = 0;
            displayedHeading = heading;
            Invalidate();
        }
        internal bool Current, Choosing, SelectingEncounter, ShowWikiPoints, Follow = true;
        internal bool ShowReading, ShowFixedChests;
        internal WikiPoint Selected;
        internal Encounter SelectedLocal;
        internal WikiPoint GuideTarget { get { return guideTarget; } }
        internal WikiPoint[] Points = new WikiPoint[0];
        internal Encounter[] Encounters = new Encounter[0];
        internal Landmark[] Pairs = new Landmark[0];
        internal HashSet<string> Completed = new HashSet<string>(StringComparer.Ordinal);
        internal HashSet<string> ManuallyCompleted = new HashSet<string>(StringComparer.Ordinal);
        internal event Action<PointF> Picked;
        internal event EventHandler FeatureIconsChanged;

        internal Bitmap FeatureIcon(WikiFeature feature)
        {
            Bitmap icon;
            return featureIcons.TryGetValue(feature, out icon) ? icon : null;
        }

        internal AtlasView()
        {
            BackColor = Theme.Canvas;
            ForeColor = Theme.Text;
            DoubleBuffered = true;
            SetStyle(ControlStyles.ResizeRedraw | ControlStyles.Selectable, true);
            TabStop = true;
            AccessibleName = "Wiki 地图，可拖动、滚轮缩放或用方向键移动";
            retryTiles.Tick += (s, e) => { retryTiles.Stop(); Invalidate(); };
            playerMotion.Tick += (s, e) => AdvancePlayerMotion(AppClock.Now);
        }

        internal void SetMap(MapDefinition selected, CancellationToken token)
        {
            DisposeTiles();
            retryTiles.Stop();
            playerMotion.Stop();
            motionStarted = headingStarted = 0;
            displayedPlayer = null;
            markerCacheSource = markerCache = null;
            SetHighlightedArea(null, false);
            visibleZoom = -1;
            loading = 0;
            map = selected;
            raster = null;
            stop = token;
            PlayerHeading = null;
            if (map != null) center = new PointF(map.Size.Width / 2f, map.Size.Height / 2f);
            needsZoom = true;
            userZoom = false;
            defaultTrackingScale = 0;
            Invalidate();
        }

        internal void SetRaster(MapRaster loaded)
        {
            raster = loaded;
            Invalidate();
        }

        internal void SetAnchorMarker(WikiPoint point, PointF? position = null)
        {
            anchorMarker = point;
            if (point != null) anchorMarkerPosition = position.GetValueOrDefault(point.Location);
            Invalidate();
        }

        internal void SetGuide(WikiPoint[] markers, WikiPoint target, string species = null, bool habitat = false,
            Image portraits = null, Rectangle portrait = default(Rectangle))
        {
            if (guideMarkers == markers && guideTarget == target && guideSpecies == species && guideHabitat == habitat &&
                guidePortraits == portraits && guidePortrait == portrait) return;
            guideMarkers = markers;
            guideTarget = target;
            guideSpecies = species;
            guideHabitat = habitat;
            guidePortraits = portraits;
            guidePortrait = portrait;
            Invalidate();
        }

        internal void SetAerialMarkers(IEnumerable<string> keys)
        {
            aerialMarkers = new HashSet<string>(keys, StringComparer.Ordinal);
            Invalidate();
        }

        internal void SetHighlightedArea(ExplorationArea area, bool restrictEncounters)
        {
            if (highlightedArea == area && restrictEncounterArea == restrictEncounters) return;
            highlightedArea = area;
            restrictEncounterArea = restrictEncounters;
            Invalidate();
        }

        internal void SetEncounterDisplay(int? kinds, bool badges)
        {
            if (visibleEncounterKinds == kinds && encounterBadges == badges) return;
            visibleEncounterKinds = kinds;
            encounterBadges = badges;
            Invalidate();
        }

        internal bool IsCompleted(WikiPoint point)
        {
            return ManuallyCompleted.Contains(point.Id) ||
                (!point.IsReferencePoint && (Completed.Contains(point.Id) || point.Keys.Any(Completed.Contains)));
        }

        internal bool IsCompleted(Encounter record)
        {
            return record.Stage == EncounterStage.Complete || ManuallyCompleted.Contains(record.WikiPointKey ?? record.Key) ||
                Completed.Contains(record.Key) || (record.WikiPointKey != null && Completed.Contains(record.WikiPointKey));
        }

        internal WikiPoint PickGuideMarker(PointF location)
        {
            if (guideSpecies == null) return null;
            PointF display = ToDisplay(location);
            return guideMarkers.Where(point => Similarity.Distance(display, ToDisplay(point.Location)) <=
                SpawnRadius(point == guideTarget) + 1)
                .OrderBy(point => Similarity.Distance(location, point.Location)).FirstOrDefault();
        }

        private float SpawnRadius(bool selected)
        {
            int radius = zoom < .18 ? 9 : 12;
            int selectionRing = selected ? 4 : 0;
            return HasGuidePortrait ? (radius + 3 + selectionRing) * 2 : radius + selectionRing;
        }

        internal void SetExpanded(bool value)
        {
            if (expanded == value) return;
            if (value) dockedWidth = Width;
            expanded = value;
            UpdateTrackingZoom();
            Constrain();
            Invalidate();
        }

        internal void CenterAt(PointF point)
        {
            center = point;
            Constrain();
            Invalidate();
        }
        internal void CenterAtPlayer()
        {
            if (!Player.HasValue) return;
            Follow = true;
            motionStarted = 0;
            if (headingStarted == 0) playerMotion.Stop();
            displayedPlayer = Player;
            CenterAt(Player.Value);
        }

        internal void Fix(PointF at, double miniScale, bool fresh, bool animate = false)
        {
            bool setScale = !Player.HasValue || (fresh && !Current);
            bool moved = !Player.HasValue || Player.Value != at;
            if (animate && !setScale && Current == fresh && !moved) return;
            Player = at;
            Current = fresh;
            EnsureZoom();
            if (setScale && Follow && !userZoom && Width > 0 && map != null)
            {
                defaultTrackingScale = miniScale;
                UpdateTrackingZoom();
            }
            if (animate && fresh && !setScale && moved && displayedPlayer.HasValue && IsHandleCreated && Visible)
            {
                motionOrigin = displayedPlayer.Value;
                motionStarted = AppClock.Now;
                playerMotion.Start();
                return;
            }
            motionStarted = 0;
            if (headingStarted == 0) playerMotion.Stop();
            PresentPlayer(at);
        }

        private void AdvancePlayerMotion(long now)
        {
            if (headingStarted != 0)
            {
                double amount = Math.Min(1, (now - headingStarted) / (double)MotionDuration);
                double delta = Math.IEEERemainder(playerHeading.Value - headingOrigin, 2 * Math.PI);
                displayedHeading = headingOrigin + delta * amount;
                if (amount >= 1) headingStarted = 0;
                Invalidate();
            }
            if (motionStarted != 0 && !Player.HasValue) motionStarted = 0;
            if (motionStarted != 0)
            {
                float amount = (float)Math.Min(1, (now - motionStarted) / (double)MotionDuration);
                PointF target = Player.Value;
                PresentPlayer(new PointF(motionOrigin.X + (target.X - motionOrigin.X) * amount,
                    motionOrigin.Y + (target.Y - motionOrigin.Y) * amount));
                if (amount >= 1) motionStarted = 0;
            }
            if (motionStarted == 0 && headingStarted == 0) playerMotion.Stop();
        }

        internal void FinishPlayerMotion()
        {
            if (!playerMotion.Enabled) return;
            playerMotion.Stop();
            motionStarted = headingStarted = 0;
            displayedHeading = playerHeading;
            if (Player.HasValue) PresentPlayer(Player.Value);
        }

        private void PresentPlayer(PointF position)
        {
            displayedPlayer = position;
            if (Follow && !Choosing && !dragging)
            {
                center = position;
                Constrain();
            }
            Invalidate();
        }

        internal static double FollowZoom(int viewWidth, int mapWidth, double miniScale)
        {
            double span = Math.Min(mapWidth, MiniFrame.Size * miniScale);
            return Math.Min(5, viewWidth / span);
        }

        protected override void OnSizeChanged(EventArgs e)
        {
            base.OnSizeChanged(e);
            if (map == null || Width <= 0 || Height <= 0) return;
            EnsureZoom();
            UpdateTrackingZoom();
            Constrain();
        }

        private void UpdateTrackingZoom()
        {
            if (userZoom || defaultTrackingScale <= 0 || map == null || Width <= 0) return;
            int trackingWidth = expanded && dockedWidth > 0 ? Math.Min(dockedWidth, Width) : Width;
            zoom = FollowZoom(trackingWidth, map.Size.Width, defaultTrackingScale);
        }

        private void EnsureZoom()
        {
            if (!needsZoom || map == null || Width <= 0 || Height <= 0) return;
            zoom = Math.Min((double)Width / map.Size.Width, (double)Height / map.Size.Height) * .94;
            needsZoom = false;
        }

        internal void Zoom(double factor) { ZoomAt(factor, new PointF(Width / 2f, Height / 2f)); }

        private void ZoomAt(double factor, PointF pointer)
        {
            if (map == null) return;
            EnsureZoom();
            PointF world = WorldAt(pointer);
            userZoom = true;
            zoom = Math.Max(.025, Math.Min(5, zoom * factor));
            PointF now = WorldAt(pointer);
            center = new PointF(center.X + world.X - now.X, center.Y + world.Y - now.Y);
            Constrain();
            Invalidate();
        }

        private PointF WorldAt(PointF p)
        {
            return new PointF(center.X + (float)((p.X - Width / 2f) / zoom), center.Y + (float)((p.Y - Height / 2f) / zoom));
        }

        private PointF ToDisplay(PointF p)
        {
            return new PointF(Width / 2f + (float)((p.X - center.X) * zoom), Height / 2f + (float)((p.Y - center.Y) * zoom));
        }

        private RectangleF VisibleWorld()
        {
            PointF tl = WorldAt(PointF.Empty), br = WorldAt(new PointF(Width, Height));
            return RectangleF.Intersect(RectangleF.FromLTRB(tl.X, tl.Y, br.X, br.Y), new RectangleF(PointF.Empty, map.Size));
        }

        private void Constrain()
        {
            if (map == null) return;
            float halfX = Math.Min(map.Size.Width / 2f, (float)(Width / (2 * zoom)));
            float halfY = Math.Min(map.Size.Height / 2f, (float)(Height / (2 * zoom)));
            center = new PointF(Math.Max(halfX, Math.Min(map.Size.Width - halfX, center.X)),
                Math.Max(halfY, Math.Min(map.Size.Height - halfY, center.Y)));
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button != MouseButtons.Left || map == null) return;
            Focus();
            Capture = true;
            dragStart = e.Location;
            startCenter = center;
            dragging = true;
            didDrag = false;
        }
        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (!dragging) return;
            int dx = e.X - dragStart.X, dy = e.Y - dragStart.Y;
            if (!didDrag && Math.Abs(dx) + Math.Abs(dy) <= 5) return;
            didDrag = true;
            Follow = false;
            center = new PointF(startCenter.X - (float)(dx / zoom), startCenter.Y - (float)(dy / zoom));
            Constrain();
            Invalidate();
        }
        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (!dragging) return;
            dragging = false;
            Capture = false;
            if (!didDrag && Picked != null) Picked(WorldAt(e.Location));
            ResumeFollowAfterClick();
        }
        protected override void OnMouseCaptureChanged(EventArgs e)
        {
            bool wasDragging = dragging;
            dragging = false;
            base.OnMouseCaptureChanged(e);
            if (wasDragging && !Capture) ResumeFollowAfterClick();
        }

        private void ResumeFollowAfterClick()
        {
            if (Follow && !didDrag && !Choosing && displayedPlayer.HasValue) CenterAt(displayedPlayer.Value);
        }
        protected override void OnMouseWheel(MouseEventArgs e) { ZoomAt(Math.Pow(1.22, (double)e.Delta / 120), e.Location); base.OnMouseWheel(e); }
        protected override bool IsInputKey(Keys keyData)
        {
            return keyData == Keys.Left || keyData == Keys.Right || keyData == Keys.Up || keyData == Keys.Down || base.IsInputKey(keyData);
        }
        protected override void OnKeyDown(KeyEventArgs e)
        {
            if (e.KeyCode == Keys.Add || e.KeyCode == Keys.Oemplus) { Zoom(1.24); e.Handled = true; }
            if (e.KeyCode == Keys.Subtract || e.KeyCode == Keys.OemMinus) { Zoom(1 / 1.24); e.Handled = true; }
            if (map != null && (e.KeyCode == Keys.Left || e.KeyCode == Keys.Right || e.KeyCode == Keys.Up || e.KeyCode == Keys.Down))
            {
                float step = (float)(42 / zoom);
                center.X += e.KeyCode == Keys.Left ? -step : e.KeyCode == Keys.Right ? step : 0;
                center.Y += e.KeyCode == Keys.Up ? -step : e.KeyCode == Keys.Down ? step : 0;
                Follow = false;
                Constrain();
                Invalidate();
                e.Handled = true;
            }
            base.OnKeyDown(e);
        }

        internal WikiPoint NearestPoint(PointF location, bool encounterOnly = false)
        {
            if (map == null) return null;
            WikiPoint best = null;
            double bestDistance = double.PositiveInfinity;
            RectangleF view = VisibleWorld();
            bool standaloneAnchor = !encounterOnly && ShowStandaloneAnchor(view);
            if (standaloneAnchor)
            {
                PointF at = ActiveAnchorPosition();
                double distance = Similarity.Distance(at, ToDisplay(location));
                if (ClientRectangle.Contains(Point.Round(at)) && distance <= PinSize / 2 + 3)
                {
                    best = anchorMarker; bestDistance = distance;
                }
            }
            foreach (WikiPoint point in Points)
            {
                if (encounterOnly && point.Feature == WikiFeature.None) continue;
                if (standaloneAnchor && point.Id == anchorMarker.Id) continue;
                if (!PointShown(point)) continue;
                double distance = Similarity.Distance(point.Location, location) * zoom;
                double hitRadius = point.Icon == WikiFeature.None ? 7 : PinSize / 2 + 2;
                if (distance > hitRadius) continue;
                bool iconOnTop = best != null && distance == bestDistance &&
                    best.Icon == WikiFeature.None && point.Icon != WikiFeature.None;
                if (distance < bestDistance || iconOnTop) { best = point; bestDistance = distance; }
            }
            return best;
        }

        internal bool PointShown(WikiPoint point)
        {
            if (point.IsReferencePoint)
                return (point.Icon == WikiFeature.Reading ? ShowReading : ShowFixedChests) &&
                    !IsCompleted(point) && (!restrictEncounterArea || highlightedArea == null || highlightedArea.Contains(point.Location));
            if (restrictEncounterArea && highlightedArea != null && point.Feature != WikiFeature.None &&
                point.AreaId != highlightedArea.Id) return false;
            if (point.Feature != WikiFeature.None && visibleEncounterKinds.HasValue && (encounterBadges || !ShowWikiPoints) && !SelectingEncounter &&
                (visibleEncounterKinds.Value & (1 << (int)point.Feature)) == 0) return false;
            return (point.Icon != WikiFeature.None || ShowWikiPoints) && !IsCompleted(point);
        }

        internal bool ShowsLocalEncounter(Encounter encounter)
        {
            string key = encounter.WikiPointKey ?? encounter.Key;
            return !IsCompleted(encounter) && !Points.Any(point => point.Id == key &&
                (encounter.WikiPointKey == null ? point.Icon != WikiFeature.None : point.Feature != WikiFeature.None)) &&
                (!restrictEncounterArea || highlightedArea == null || highlightedArea.Contains(encounter.Location));
        }

        internal Encounter PickLocalEncounter(PointF location)
        {
            if (map == null) return null;
            RectangleF view = VisibleWorld();
            return Encounters.Where(record => view.Contains(record.Location) &&
                Similarity.Distance(location, record.Location) * zoom <= 12 && ShowsLocalEncounter(record))
                .OrderBy(record => Similarity.Distance(location, record.Location)).FirstOrDefault();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            Graphics g = e.Graphics;
            int previousZoom = visibleZoom;
            Rectangle previousTiles = visibleTiles;
            visibleZoom = -1;
            retryTiles.Stop();
            EnsureZoom();
            if (map == null || raster == null)
            {
                TextRenderer.DrawText(g, "等待 Wiki 底图", Font, ClientRectangle, Theme.Muted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
                return;
            }
            RectangleF view = VisibleWorld();
            g.InterpolationMode = InterpolationMode.Bilinear;
            g.PixelOffsetMode = PixelOffsetMode.Half;
            if (!view.IsEmpty)
            {
                double scale = (double)raster.Image.Width / map.Size.Width;
                var source = new RectangleF((float)(view.X * scale), (float)(view.Y * scale), (float)(view.Width * scale), (float)(view.Height * scale));
                RectangleF dest = ScreenRect(view.X, view.Y, view.Width, view.Height);
                g.DrawImage(raster.Image, dest, source, GraphicsUnit.Pixel);
                if (map.TileUrl != null) PaintTiles(g, view, previousZoom, previousTiles);
            }
            g.SmoothingMode = SmoothingMode.AntiAlias;
            if (highlightedArea != null)
            {
                PointF[] outline = highlightedArea.Outline.Select(ToDisplay).ToArray();
                GraphicsState saved = g.Save();
                g.SetClip(ScreenRect(view.X, view.Y, view.Width, view.Height), CombineMode.Intersect);
                using (var fill = new SolidBrush(Color.FromArgb(24, Theme.Mint)))
                using (var border = new Pen(Theme.Mint, 2))
                {
                    g.FillPolygon(fill, outline);
                    g.DrawPolygon(border, outline);
                }
                g.Restore(saved);
            }
            PaintMarkers(g, view);
        }

        private RectangleF ScreenRect(double left, double top, double width, double height)
        {
            PointF tl = ToDisplay(new PointF((float)left, (float)top));
            return new RectangleF(tl.X, tl.Y, (float)(width * zoom), (float)(height * zoom));
        }

        private void PaintTiles(Graphics g, RectangleF view, int previousZoom, Rectangle previousTiles)
        {
            int z = Math.Max(map.MinZoom, Math.Min(map.MaxZoom, (int)Math.Round(7 + Math.Log(zoom, 2))));
            if (z == map.MinZoom) return;
            double stride = MapDefinition.UnitsPerTile(z);
            int left = map.TileX(view.Left, z), right = map.TileX(view.Right - .0001, z);
            int top = map.TileY(view.Top, z), bottom = map.TileY(view.Bottom - .0001, z);
            visibleZoom = z;
            visibleTiles = Rectangle.FromLTRB(left, top, right + 1, bottom + 1);
            long age = AppClock.Now;
            long nextRetry = long.MaxValue;
            bool failed = false, exhausted = false, permanent = false;
            for (int y = top; y <= bottom; y++)
                for (int x = left; x <= right; x++)
                {
                    var tile = new Tile(z, x, y);
                    TileEntry entry;
                    if (!tiles.TryGetValue(tile, out entry))
                    {
                        if (loading < 4 && !stop.IsCancellationRequested)
                        {
                            entry = new TileEntry { Used = age };
                            tiles.Add(tile, entry);
                            Fetch(tile, entry);
                        }
                        continue;
                    }
                    entry.Used = age;
                    if (z != previousZoom || !previousTiles.Contains(x, y)) entry.ReenterViewport();
                    if (entry.Image != null)
                        g.DrawImage(entry.Image, ScreenRect(map.Size.Width / 2.0 + x * stride, map.Size.Height / 2.0 + y * stride, stride, stride));
                    else if (!entry.Loading)
                    {
                        failed = true;
                        if (!entry.CanRetry)
                        {
                            exhausted |= !entry.PermanentFailure;
                            permanent |= entry.PermanentFailure;
                            continue;
                        }
                        if (age >= entry.RetryAfter && loading < 4 && !stop.IsCancellationRequested) Fetch(tile, entry);
                        else if (entry.RetryAfter > age) nextRetry = Math.Min(nextRetry, entry.RetryAfter);
                    }
                }
            if (nextRetry != long.MaxValue && !stop.IsCancellationRequested)
            {
                retryTiles.Interval = (int)Math.Max(50, nextRetry - AppClock.Now);
                retryTiles.Start();
            }
            if (failed)
                TextRenderer.DrawText(g, permanent ? "部分细节瓦片不可用，切换地图后可重新检查" :
                    exhausted ? "部分细节瓦片未载入，可移出视野后返回重试" : "部分细节瓦片未载入",
                    Font, new Rectangle(10, Height - 28, Width - 20, 22),
                    Theme.Text, Theme.Canvas, TextFormatFlags.Bottom | TextFormatFlags.NoPrefix);
        }

        private async void Fetch(Tile tile, TileEntry entry)
        {
            MapDefinition source = map;
            CancellationToken token = stop;
            entry.Loading = true;
            entry.Attempts++;
            loading++;
            Bitmap image = null;
            bool transient = false;
            try { image = await Task.Run(() => WikiClient.LoadTile(source, tile, token), token); }
            catch (OperationCanceledException) { }
            catch (WikiClient.TransientDownloadException) { transient = true; }
            catch (WebException) { }
            catch (InvalidDataException) { }
            catch (IOException) { transient = true; }
            catch (ArgumentException) { }
            finally
            {
                TileEntry current;
                if (token.IsCancellationRequested || IsDisposed || source != map || !tiles.TryGetValue(tile, out current) || current != entry)
                {
                    if (image != null) image.Dispose();
                }
                else
                {
                    entry.Image = image;
                    entry.Loading = false;
                    if (image == null) entry.RecordFailure(transient, AppClock.Now);
                    loading--;
                    int budget = visibleZoom < 0 ? 92 : Math.Max(92, visibleTiles.Width * visibleTiles.Height + 4);
                    var expired = tiles.Where(p => !p.Value.Loading &&
                        (p.Key.Zoom != visibleZoom || !visibleTiles.Contains(p.Key.X, p.Key.Y)))
                        .OrderBy(p => p.Value.Used).Take(Math.Max(0, tiles.Count - budget)).ToArray();
                    foreach (var old in expired)
                    {
                        if (old.Value.Image != null) old.Value.Image.Dispose();
                        tiles.Remove(old.Key);
                    }
                    Invalidate();
                }
            }
        }

        private void PaintMarkers(Graphics g, RectangleF view)
        {
            WikiPoint[] visiblePoints = PointsNearView(view);
            bool standaloneAnchor = ShowStandaloneAnchor(view);
            using (var pointColor = new SolidBrush(Color.FromArgb(160, 230, 238, 233)))
            using (var registeredColor = new SolidBrush(Color.FromArgb(220, 167, 255)))
            using (var pendingColor = new SolidBrush(Theme.Gold))
            using (var ink = new SolidBrush(Theme.Canvas))
            using (var edge = new Pen(Theme.Canvas, 2.5f) { LineJoin = LineJoin.Round })
            {
                foreach (WikiPoint point in visiblePoints)
                {
                    if (standaloneAnchor && point.Id == anchorMarker.Id) continue;
                    if (point.Icon != WikiFeature.None || !view.Contains(point.Location) || !PointShown(point)) continue;
                    PointF p = ToDisplay(point.Location);
                    float r = point == Selected ? 7 : 1.9f;
                    g.FillEllipse(point == Selected ? Brushes.White : pointColor, p.X - r, p.Y - r, 2 * r, 2 * r);
                    if (point == Selected) g.DrawEllipse(edge, p.X - r, p.Y - r, 2 * r, 2 * r);
                }
                PaintPins(g, view, visiblePoints);
                foreach (Encounter encounter in Encounters)
                {
                    if (!view.Contains(encounter.Location) || !ShowsLocalEncounter(encounter)) continue;
                    PointF p = ToDisplay(encounter.Location);
                    if (encounter.Stage == EncounterStage.Pending)
                    {
                        var badge = new[]
                        {
                            new PointF(p.X - 5, p.Y - 10), new PointF(p.X + 5, p.Y - 10),
                            new PointF(p.X + 10, p.Y - 5), new PointF(p.X + 10, p.Y + 5),
                            new PointF(p.X + 5, p.Y + 10), new PointF(p.X - 5, p.Y + 10),
                            new PointF(p.X - 10, p.Y + 5), new PointF(p.X - 10, p.Y - 5)
                        };
                        g.FillPolygon(pendingColor, badge);
                        g.DrawPolygon(edge, badge);
                        g.FillRectangle(ink, p.X - 1.2f, p.Y - 5, 2.4f, 6);
                        g.FillEllipse(ink, p.X - 1.25f, p.Y + 3, 2.5f, 2.5f);
                    }
                    else
                    {
                        var diamond = new[] { new PointF(p.X, p.Y - 10), new PointF(p.X + 10, p.Y), new PointF(p.X, p.Y + 10), new PointF(p.X - 10, p.Y) };
                        g.FillPolygon(registeredColor, diamond);
                        g.DrawPolygon(edge, diamond);
                        g.FillEllipse(ink, p.X - 2, p.Y - 2, 4, 4);
                    }
                    if (encounter == SelectedLocal)
                        using (var selection = new Pen(Theme.Gold, 2))
                            g.DrawEllipse(selection, p.X - 13, p.Y - 13, 26, 26);
                }
                if (standaloneAnchor) PaintActiveAnchor(g);
                for (int i = 0; i < Pairs.Length; i++) PaintLabel(g, ToDisplay(Pairs[i].To), (i + 1).ToString(), Theme.Gold);
                PointF? shownPlayer = displayedPlayer ?? Player;
                PaintGuide(g, view, shownPlayer);
                if (shownPlayer.HasValue) PaintPlayer(g, ToDisplay(shownPlayer.Value), edge);
            }
        }

        private void PaintGuide(Graphics graphics, RectangleF view, PointF? player)
        {
            if (guideMarkers.Length == 0 && guideTarget == null) return;
            bool chipo = guideSpecies != null;
            if (!chipo && guideTarget != null && !PointShown(guideTarget)) return;
            using (var fill = new SolidBrush(Theme.Gold))
            using (var edge = new Pen(Theme.Canvas, 4))
            using (var line = new Pen(Theme.Gold, 2) { DashPattern = new[] { 3f, 2.5f } })
            using (var markerBorder = new Pen(Color.White, 2))
            using (var markerFill = new SolidBrush(Theme.Teal))
            using (var targetBorder = new Pen(Theme.Gold, 2))
            {
                if (guideTarget != null && Current && player.HasValue)
                {
                    PointF start = ToDisplay(player.Value), end = ToDisplay(guideTarget.Location);
                    end = GuideEnd(start, end, ClientRectangle);
                    float dx = end.X - start.X, dy = end.Y - start.Y;
                    double length = Math.Sqrt(dx * dx + dy * dy);
                    if (length >= 3)
                    {
                        graphics.DrawLine(edge, start, end);
                        graphics.DrawLine(line, start, end);
                        float x = (float)(dx / length), y = (float)(dy / length);
                        float head = (float)Math.Min(10, length);
                        graphics.FillPolygon(fill, new[] { end, new PointF(end.X - head * x + 4 * y, end.Y - head * y - 4 * x),
                            new PointF(end.X - head * x - 4 * y, end.Y - head * y + 4 * x) });
                    }
                }
                for (int i = 0; i < guideMarkers.Length; i++)
                {
                    WikiPoint point = guideMarkers[i];
                    if (!view.Contains(point.Location)) continue;
                    PointF display = ToDisplay(point.Location);
                    float radius = SpawnRadius(false);
                    var dot = new RectangleF(display.X - radius, display.Y - radius, radius * 2, radius * 2);
                    graphics.DrawEllipse(edge, dot);
                    if (!guideHabitat && !point.ConditionalSpawnFor(guideSpecies)) graphics.FillEllipse(markerFill, dot);
                    graphics.DrawEllipse(markerBorder, dot);
                    Rectangle content = Rectangle.Round(dot);
                    if (HasGuidePortrait)
                        Theme.DrawArtwork(graphics, guidePortraits, guidePortrait, Rectangle.Inflate(content, -4, -4));
                    else
                        TextRenderer.DrawText(graphics, (i + 1).ToString(), Theme.DetailFont, content,
                            Color.White, Theme.CardText | TextFormatFlags.HorizontalCenter);
                }
                if (guideTarget != null && view.Contains(guideTarget.Location))
                {
                    PointF display = ToDisplay(guideTarget.Location);
                    float radius = chipo ? SpawnRadius(true) : PinSize / 2 + 4;
                    var ring = new RectangleF(display.X - radius, display.Y - radius, radius * 2, radius * 2);
                    graphics.DrawEllipse(edge, ring);
                    graphics.DrawEllipse(targetBorder, ring);
                }
            }
        }

        internal static PointF GuideEnd(PointF start, PointF target, RectangleF bounds)
        {
            if (bounds.Contains(target)) return target;
            float dx = target.X - start.X, dy = target.Y - start.Y, ratio = 1;
            if (target.X < bounds.Left && dx < 0) ratio = Math.Min(ratio, (bounds.Left - start.X) / dx);
            if (target.X > bounds.Right && dx > 0) ratio = Math.Min(ratio, (bounds.Right - start.X) / dx);
            if (target.Y < bounds.Top && dy < 0) ratio = Math.Min(ratio, (bounds.Top - start.Y) / dy);
            if (target.Y > bounds.Bottom && dy > 0) ratio = Math.Min(ratio, (bounds.Bottom - start.Y) / dy);
            ratio = Math.Max(0, ratio);
            return new PointF(start.X + dx * ratio, start.Y + dy * ratio);
        }

        internal void RequestFeatureIcons()
        {
            if (iconsRequested) return;
            iconsRequested = true;
            foreach (WikiFeature feature in new[] { WikiFeature.ChipoPuzzle, WikiFeature.ExplorationChallenge, WikiFeature.Umi,
                WikiFeature.Astraxiom, WikiFeature.StarNode, WikiFeature.SimpleNode, WikiFeature.TeleportPortal })
                LoadFeatureIcon(feature);
        }

        private async void LoadFeatureIcon(WikiFeature feature)
        {
            CancellationToken token = iconLoad.Token;
            try
            {
                Bitmap icon = await Task.Run(() => WikiClient.LoadFeatureIcon(feature, token), token);
                if (IsDisposed || token.IsCancellationRequested) { icon.Dispose(); return; }
                featureIcons.Add(feature, icon);
                Invalidate();
                var changed = FeatureIconsChanged;
                if (changed != null) changed(this, EventArgs.Empty);
            }
            catch (OperationCanceledException) { }
            catch (Exception error)
            {
                if (!(error is WebException || error is IOException || error is InvalidDataException || error is ArgumentException ||
                    error is System.Runtime.InteropServices.ExternalException || error is OutOfMemoryException)) throw;
                System.Diagnostics.Trace.TraceWarning("无法加载 Wiki 专属图标，显示内置符号。{0}", error.Message);
            }
        }

        private float PinSize { get { return zoom < .18 ? 30 : 40; } }

        private bool ShowStandaloneAnchor(RectangleF view)
        {
            return anchorMarker != null && view.Contains(anchorMarkerPosition) && !Points.Any(point => point.Icon != WikiFeature.None &&
                point.Id == anchorMarker.Id && view.Contains(point.Location) && PointShown(point));
        }

        private WikiPoint[] PointsNearView(RectangleF view)
        {
            if (markerCacheSource != Points || !markerCacheBounds.Contains(view) ||
                markerCacheBounds.Width > 3 * view.Width || markerCacheBounds.Height > 3 * view.Height)
            {
                markerCacheSource = Points;
                markerCacheBounds = RectangleF.Inflate(view, view.Width / 3, view.Height / 3);
                markerCache = Points.Where(point => markerCacheBounds.Contains(point.Location)).ToArray();
            }
            return markerCache;
        }

        private void PaintPins(Graphics graphics, RectangleF view, WikiPoint[] visiblePoints)
        {
            WikiPoint selectedPin = null;
            foreach (WikiPoint point in visiblePoints)
            {
                if (point.Icon == WikiFeature.None || !view.Contains(point.Location) || !PointShown(point)) continue;
                PointF display = ToDisplay(point.Location);
                if (Selected != null && point.Id == Selected.Id) selectedPin = point;
                else PaintPin(graphics, point.Icon, display, PinSize);
                if (aerialMarkers.Contains(point.Id))
                    PaintLabel(graphics, new PointF(display.X + PinSize / 2, display.Y - PinSize / 2), "空", Theme.Gold);
            }
            if (selectedPin != null)
            {
                PointF display = ToDisplay(selectedPin.Location);
                PaintPin(graphics, selectedPin.Icon, display, PinSize + 2);
                if (selectedPin.Feature != WikiFeature.None || selectedPin.IsReferencePoint)
                {
                    float radius = PinSize / 2 + 4;
                    using (var selection = new Pen(Theme.Gold, 2))
                        graphics.DrawEllipse(selection, display.X - radius, display.Y - radius, radius * 2, radius * 2);
                }
            }
        }

        private PointF ActiveAnchorPosition()
        {
            PointF at = ToDisplay(anchorMarkerPosition);
            PointF? shownPlayer = displayedPlayer ?? Player;
            if (shownPlayer.HasValue && Similarity.Distance(ToDisplay(shownPlayer.Value), at) < PinSize / 2 + 16)
            {
                float gap = PinSize / 2 + 20;
                at.Y += at.Y >= gap + PinSize / 2 + 5 ? -gap : gap;
            }
            return at;
        }

        private void PaintActiveAnchor(Graphics graphics)
        {
            PointF landing = ToDisplay(anchorMarkerPosition);
            PointF at = ActiveAnchorPosition();
            if (landing != at) graphics.DrawLine(Pens.White, landing, at);
            WikiFeature icon = anchorMarker.Icon == WikiFeature.None ? WikiFeature.TeleportPortal : anchorMarker.Icon;
            float size = Selected != null && Selected.Id == anchorMarker.Id ? PinSize + 2 : PinSize;
            PaintPin(graphics, icon, at, size);
        }

        internal static void PaintReferenceGlyph(Graphics graphics, WikiFeature feature, PointF p, float size)
        {
            float unit = size / 8;
            using (var outline = new Pen(Color.White, 1.4f) { LineJoin = LineJoin.Round })
            {
                if (feature == WikiFeature.Reading)
                {
                    graphics.DrawPolygon(outline, new[] {
                        new PointF(p.X - 2.4f * unit, p.Y - 1.7f * unit), new PointF(p.X, p.Y - unit),
                        new PointF(p.X + 2.4f * unit, p.Y - 1.7f * unit), new PointF(p.X + 2.4f * unit, p.Y + 1.3f * unit),
                        new PointF(p.X, p.Y + 2 * unit), new PointF(p.X - 2.4f * unit, p.Y + 1.3f * unit) });
                    graphics.DrawLine(outline, p.X, p.Y - unit, p.X, p.Y + 2 * unit);
                }
                else
                {
                    graphics.DrawRectangle(outline, p.X - 2.4f * unit, p.Y - 1.65f * unit, 4.8f * unit, 3.4f * unit);
                    graphics.DrawLine(outline, p.X - 2.4f * unit, p.Y - .35f * unit, p.X + 2.4f * unit, p.Y - .35f * unit);
                    graphics.DrawLine(outline, p.X, p.Y - .35f * unit, p.X, p.Y + .65f * unit);
                }
            }
        }

        private void PaintPin(Graphics graphics, WikiFeature feature, PointF p, float size)
        {
            if (encounterBadges && feature >= WikiFeature.ChipoPuzzle && feature <= WikiFeature.Astraxiom)
            {
                var bounds = new RectangleF(p.X - size / 2, p.Y - size / 2, size, size);
                using (var fill = new SolidBrush(Theme.Teal))
                using (var ring = new Pen(Color.White, 1.6f))
                {
                    graphics.FillEllipse(fill, bounds);
                    graphics.DrawEllipse(ring, bounds);
                }
                size *= .66f;
            }
            Brush white = Brushes.White;
            Bitmap icon = FeatureIcon(feature);
            if (icon != null)
            {
                float scale = size / Math.Max(icon.Width, icon.Height);
                float w = icon.Width * scale, h = icon.Height * scale;
                graphics.DrawImage(icon, p.X - w / 2, p.Y - h / 2, w, h);
                return;
            }

            float unit = size / 8;
            switch (feature)
            {
                case WikiFeature.Reading:
                case WikiFeature.FixedChest:
                    using (var background = new SolidBrush(feature == WikiFeature.Reading ? Theme.Teal : Color.FromArgb(113, 67, 34)))
                    {
                        var badge = new RectangleF(p.X - size / 2, p.Y - size / 2, size, size);
                        graphics.FillEllipse(background, badge);
                        graphics.DrawEllipse(Pens.White, badge);
                    }
                    PaintReferenceGlyph(graphics, feature, p, size);
                    break;
                case WikiFeature.ChipoPuzzle:
                    graphics.FillRectangle(white, p.X - 2.6f * unit, p.Y - 2 * unit, 5.2f * unit, 5 * unit);
                    graphics.FillEllipse(white, p.X - 1.3f * unit, p.Y - 3.9f * unit, 2.6f * unit, 2.6f * unit);
                    break;
                case WikiFeature.ExplorationChallenge:
                    graphics.FillRectangle(white, p.X - 2.5f * unit, p.Y - 3.4f * unit, unit, 7 * unit);
                    graphics.FillPolygon(white, new[] { new PointF(p.X - 2 * unit, p.Y - 3.4f * unit),
                        new PointF(p.X + 3 * unit, p.Y - 3.4f * unit), new PointF(p.X + 1.6f * unit, p.Y - 1.1f * unit),
                        new PointF(p.X + 3 * unit, p.Y + unit), new PointF(p.X - 2 * unit, p.Y + unit) });
                    break;
                case WikiFeature.Umi:
                    graphics.FillEllipse(white, p.X - 3.1f * unit, p.Y - 2.25f * unit, 6.2f * unit, 5.5f * unit);
                    graphics.FillEllipse(white, p.X - 2.05f * unit, p.Y - 3.8f * unit, 1.65f * unit, 3 * unit);
                    graphics.FillEllipse(white, p.X + .4f * unit, p.Y - 3.8f * unit, 1.65f * unit, 3 * unit);
                    break;
                case WikiFeature.Astraxiom:
                case WikiFeature.StarNode:
                    graphics.FillPolygon(white, new[] { new PointF(p.X, p.Y - 4 * unit), new PointF(p.X + unit, p.Y - unit),
                        new PointF(p.X + 4 * unit, p.Y), new PointF(p.X + unit, p.Y + unit), new PointF(p.X, p.Y + 4 * unit),
                        new PointF(p.X - unit, p.Y + unit), new PointF(p.X - 4 * unit, p.Y), new PointF(p.X - unit, p.Y - unit) });
                    break;
                case WikiFeature.SimpleNode:
                    graphics.FillPolygon(white, new[] { new PointF(p.X, p.Y - 4 * unit), new PointF(p.X + 2.6f * unit, p.Y + unit),
                        new PointF(p.X, p.Y + 2.5f * unit), new PointF(p.X - 2.6f * unit, p.Y + unit) });
                    graphics.FillRectangle(white, p.X - 3 * unit, p.Y + 3 * unit, 6 * unit, unit);
                    break;
                case WikiFeature.TeleportPortal:
                    using (var portal = new Pen(white, unit))
                    {
                        graphics.DrawArc(portal, p.X - 2.7f * unit, p.Y - 3.9f * unit, 5.4f * unit, 5.4f * unit, 180, 180);
                        graphics.DrawLine(portal, p.X - 2.7f * unit, p.Y - 1.2f * unit, p.X - 2.7f * unit, p.Y + 3 * unit);
                        graphics.DrawLine(portal, p.X + 2.7f * unit, p.Y - 1.2f * unit, p.X + 2.7f * unit, p.Y + 3 * unit);
                    }
                    break;
            }
        }

        private void PaintPlayer(Graphics graphics, PointF at, Pen edge)
        {
            if (!Current || !displayedHeading.HasValue)
            {
                using (var fill = new SolidBrush(Current ? Color.FromArgb(120, 245, 232) : Theme.Muted))
                {
                    var dot = new RectangleF(at.X - 6, at.Y - 6, 12, 12);
                    graphics.FillEllipse(fill, dot);
                    graphics.DrawEllipse(edge, dot);
                }
                return;
            }
            double angle = displayedHeading.Value;
            float x = (float)Math.Cos(angle), y = (float)Math.Sin(angle);
            var arrow = new[]
            {
                new PointF(at.X + x * 16, at.Y + y * 16),
                new PointF(at.X - x * 8 - y * 8, at.Y - y * 8 + x * 8),
                new PointF(at.X - x * 4, at.Y - y * 4),
                new PointF(at.X - x * 8 + y * 8, at.Y - y * 8 - x * 8)
            };
            using (var fill = new SolidBrush(Color.FromArgb(249, 184, 64)))
            using (var rim = new Pen(Color.FloralWhite, 1.5f) { LineJoin = LineJoin.Round })
            {
                graphics.DrawPolygon(edge, arrow);
                graphics.FillPolygon(fill, arrow);
                graphics.DrawPolygon(rim, arrow);
            }
        }

        internal void PaintLabel(Graphics g, PointF p, string text, Color back)
        {
            Size size = TextRenderer.MeasureText(text, Font);
            Rectangle rect = new Rectangle((int)p.X - size.Width / 2, (int)p.Y - size.Height - 5, size.Width, size.Height);
            using (var brush = new SolidBrush(back)) g.FillRectangle(brush, rect);
            TextRenderer.DrawText(g, text, Font, rect, Theme.Canvas, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
        }

        private void DisposeTiles()
        {
            foreach (TileEntry tile in tiles.Values) if (tile.Image != null) tile.Image.Dispose();
            tiles.Clear();
        }
        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                iconLoad.Cancel();
                iconLoad.Dispose();
                foreach (Bitmap icon in featureIcons.Values) icon.Dispose();
                featureIcons.Clear();
                retryTiles.Dispose();
                playerMotion.Dispose();
                DisposeTiles();
            }
            base.Dispose(disposing);
        }
    }

    internal sealed class MiniMapView : Control
    {
        private MiniFrame frame;
        private Bitmap preview;
        internal PointF[] Marks = new PointF[0];
        internal bool Choosing;
        internal event Action<PointF> Picked;

        internal MiniMapView()
        {
            BackColor = Theme.Canvas;
            ForeColor = Theme.Muted;
            DoubleBuffered = true;
            SetStyle(ControlStyles.ResizeRedraw, true);
            AccessibleName = "游戏小地图预览";
        }

        internal void SetFrame(MiniFrame next)
        {
            if (frame == next) return;
            frame = next;
            if (preview != null) preview.Dispose();
            preview = null;
            Invalidate();
        }

        private Rectangle Circle()
        {
            int size = Math.Min(Width, Height) - 8;
            return new Rectangle((Width - size) / 2, (Height - size) / 2, size, size);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            Graphics g = e.Graphics;
            Rectangle circle = Circle();
            if (circle.Width <= 0) return;
            if (frame == null)
            {
                TextRenderer.DrawText(g, "等待画面", Font, ClientRectangle, Theme.Muted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
                return;
            }
            if (preview == null) preview = frame.Preview();
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (var shape = new GraphicsPath())
            using (var outline = new Pen(Choosing ? Theme.Gold : Theme.Control, 2))
            {
                shape.AddEllipse(circle);
                g.SetClip(shape);
                g.InterpolationMode = InterpolationMode.HighQualityBilinear;
                g.DrawImage(preview, circle);
                g.ResetClip();
                g.DrawEllipse(outline, circle);
            }
            for (int i = 0; i < Marks.Length; i++)
            {
                PointF point = Marks[i];
                int x = circle.X + (int)(point.X * circle.Width / MiniFrame.Size), y = circle.Y + (int)(point.Y * circle.Height / MiniFrame.Size);
                var label = new Rectangle(x - 8, y - 8, 16, 16);
                using (var background = new SolidBrush(Theme.Gold)) g.FillEllipse(background, label);
                TextRenderer.DrawText(g, (i + 1).ToString(), Font, label, Theme.Canvas, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
            }
        }

        protected override void OnMouseClick(MouseEventArgs e)
        {
            base.OnMouseClick(e);
            if (Picked == null || !Choosing || e.Button != MouseButtons.Left) return;
            Rectangle view = Circle();
            if (!view.Contains(e.Location)) return;
            var at = new PointF((e.X - view.X) * (float)MiniFrame.Size / view.Width, (e.Y - view.Y) * (float)MiniFrame.Size / view.Height);
            if (MiniFrame.Inside(at, 88)) Picked(at);
        }
        protected override void Dispose(bool disposing) { if (disposing && preview != null) preview.Dispose(); base.Dispose(disposing); }
    }
}
