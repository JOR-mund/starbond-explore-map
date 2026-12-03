using System;
using System.Collections;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;

namespace StarbondMap
{
    internal enum AccountPage { Hud, Profile, Tasks, CatalogList, CatalogDetail, CatalogFilter, HomeCenter, HomeEntry, HomeExit }

    internal sealed class MainStoryProgress
    {
        internal const string NoTask = "暂无主线任务";
        internal readonly string Title, Objective;
        internal readonly byte[] Image;

        internal MainStoryProgress(string title, string objective, byte[] image = null)
        {
            Title = title;
            Objective = objective;
            Image = image;
        }
    }

    internal static partial class ScreenText
    {
        private const string Runtime = ", System.Runtime.WindowsRuntime, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089";
        private static readonly Rectangle ProfileLevel = new Rectangle(511, 40, 75, 44);
        private static readonly Rectangle ProfileLink = new Rectangle(98, 167, 130, 48);
        private static readonly Rectangle HudShortcut = new Rectangle(30, 66, 41, 36);
        private static readonly Rectangle HudShortcutText = new Rectangle(38, 74, 27, 15);
        private static readonly Rectangle HomeBadge = new Rectangle(322, 40, 29, 25);
        private static readonly Rectangle HomeCaption = new Rectangle(359, 31, 118, 30);
        private static readonly Rectangle HomeManagement = new Rectangle(1732, 670, 112, 46);
        private static readonly Rectangle TaskTracker = new Rectangle(72, 250, 250, 197);
        private static readonly Rectangle TaskHeader = new Rectangle(89, 23, 69, 54);
        private static readonly Rectangle StoryTab = new Rectangle(715, 963, 115, 40);
        private static readonly Rectangle StoryTitle = new Rectangle(323, 159, 510, 36);
        private static readonly Rectangle StoryGoal = new Rectangle(1267, 793, 322, 47);
        private static readonly Rectangle CatalogHeader = new Rectangle(89, 23, 126, 54);
        private static readonly Rectangle CatalogOverview = new Rectangle(1560, 22, 142, 47);
        private static readonly Rectangle CatalogInformation = new Rectangle(797, 40, 61, 25);
        private static readonly Rectangle CatalogFilterTitle = new Rectangle(298, 255, 52, 36);
        private static readonly Rectangle CatalogFilterCount = new Rectangle(584, 309, 44, 35);
        private static readonly Rectangle CatalogFilterElement = new Rectangle(475, 306, 150, 41);
        private static readonly Rectangle CatalogFilterReset = new Rectangle(1103, 852, 135, 45);
        private static readonly Rectangle CatalogFilterConfirm = new Rectangle(1419, 851, 121, 47);
        private static readonly Rectangle ProfileHome = new Rectangle(738, 982, 72, 48);
        private static readonly Rectangle ProfileCatalog = new Rectangle(1279, 982, 130, 49);
        private static readonly Rectangle Prompt = new Rectangle(800, 501, 320, 67);
        private static readonly Rectangle PromptConfirm = new Rectangle(1180, 640, 140, 43);
        private static readonly Regex MenuLevel = new Regex(@"^L(?:v)?[.:·]?([0-9]{1,3})$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        private static readonly Regex BadgeLevel = new Regex(@"^([0-9]{1,3})$", RegexOptions.CultureInvariant);

        internal static AccountPage? ReadAccountPage(Bitmap game)
        {
            if (GameWindow.IsLoadingScreen(game, new Rectangle(Point.Empty, game.Size)))
                return null;
            if (IsHomeEntry(game)) return AccountPage.HomeEntry;
            if (IsHomeExit(game)) return AccountPage.HomeExit;
            if (IsCatalogFilterPanel(game)) return AccountPage.CatalogFilter;
            if (IsHud(game)) return AccountPage.Hud;
            if (IsProfile(game)) return AccountPage.Profile;
            if (IsTasks(game)) return AccountPage.Tasks;
            AccountPage? catalog = ReadCatalogPage(game);
            if (catalog.HasValue) return catalog;
            if (HasText(game, CatalogHeader, "家园中枢")) return AccountPage.HomeCenter;
            return null;
        }

        internal static bool IsHud(Bitmap game)
        {
            Func<string, bool> isEscape = text => Compact(text).Equals("Esc", StringComparison.OrdinalIgnoreCase);
            return ReadRegion(game, HudShortcutText, 4).Any(isEscape) || ReadRegion(game, HudShortcut, 3).Any(isEscape);
        }

        internal static bool IsProfile(Bitmap game)
        {
            return ReadRegion(game, ProfileLink, 2).Select(Compact)
                .Any(text => text.StartsWith("连结力", StringComparison.Ordinal));
        }

        internal static bool IsTasks(Bitmap game) { return HasText(game, TaskHeader, "任务"); }

        internal static bool IsStoryTab(Bitmap game) { return HasText(game, StoryTab, "星之旅谣"); }

        internal static AccountPage? ReadCatalogPage(Bitmap game)
        {
            if (!CanReadCatalog(game) || (!HasText(game, CatalogHeader, "星临图志") &&
                !HasText(game, CatalogHeader, "星临图志", 3, CatalogNumberInk))) return null;
            if (HasSelectedCatalogInformationTab(game)) return AccountPage.CatalogDetail;
            if (HasText(game, CatalogOverview, "属性加成总览") || HasText(game, CatalogOverview, "属性加成总览", 3))
                return AccountPage.CatalogList;
            if (HasText(game, CatalogInformation, "信息") &&
                HasText(game, new Rectangle(1060, 40, 81, 25), "栖息地")) return AccountPage.CatalogDetail;
            return null;
        }

        internal static bool IsCatalogInformation(Bitmap game)
        {
            if (game == null || game.Width != GameWindow.ExpectedClient.Width || game.Height < 100) return false;
            Color tab = game.GetPixel(746, 54);
            if (!WhiteText(tab.R, tab.G, tab.B)) return false;
            return HasSelectedCatalogInformationTab(game) || ReadCatalogPage(game) == AccountPage.CatalogDetail;
        }

        private static bool HasSelectedCatalogInformationTab(Bitmap game)
        {
            return game.GetPixel(746, 54).R >= 230 && game.GetPixel(885, 54).R >= 230 &&
                CatalogTabGray(game.GetPixel(951, 54)) && CatalogTabGray(game.GetPixel(987, 44)) &&
                CatalogTabGray(game.GetPixel(987, 64)) && CatalogTabGray(game.GetPixel(1160, 51)) &&
                game.GetPixel(990, 27).R >= 192 && game.GetPixel(990, 84).R >= 192;
        }

        private static bool CatalogTabGray(Color color)
        {
            return color.R >= 109 && color.R <= 128 && Math.Abs(color.R - color.G) <= 8 &&
                Math.Abs(color.R - color.B) <= 8;
        }

        internal static bool? ReadCatalogFilter(Bitmap game)
        {
            if (!CanReadCatalog(game)) return null;
            bool visibleSelection;
            bool? choices = ReadCatalogFilterOptions(game, out visibleSelection);
            if (!HasCatalogFilterIdentity(game, choices.HasValue)) return null;
            bool? digits = ParseCatalogFilterCount(ReadRegion(game, CatalogFilterCount, 4));
            bool? caption = ParseCatalogFilterCount(ReadRegion(game, CatalogFilterElement, 3, CatalogNumberInk)) ??
                ParseCatalogFilterCount(ReadRegion(game, CatalogFilterElement, 2));
            return ConfirmCatalogFilterState(choices, visibleSelection, digits, caption);
        }

        internal static bool IsCatalogFilterPanel(Bitmap game)
        {
            if (!CanReadCatalog(game)) return false;
            bool selected;
            return HasCatalogFilterIdentity(game, ReadCatalogFilterOptions(game, out selected).HasValue);
        }

        private static bool HasCatalogFilterIdentity(Bitmap game, bool hasOptions)
        {
            return (hasOptions && HasText(game, CatalogFilterConfirm, "确认")) || HasCatalogFilterLabels(game);
        }

        internal static bool? ConfirmCatalogFilterState(bool? options, bool visibleSelection, bool? digits, bool? caption)
        {
            if (digits.HasValue && caption.HasValue && digits != caption) return null;
            bool? count = digits ?? caption;
            if ((options.HasValue && count.HasValue && options != count) || (visibleSelection && count == false))
                return null;
            return options ?? count;
        }

        private static bool HasCatalogFilterLabels(Bitmap game)
        {
            return (HasText(game, CatalogFilterTitle, "筛选", 3) || HasText(game, CatalogFilterTitle, "筛选", 4)) &&
                HasText(game, CatalogFilterReset, "重置筛选") && HasText(game, CatalogFilterConfirm, "确认");
        }

        internal static bool? ReadCatalogFilterOptions(Bitmap game, out bool visibleSelection)
        {
            visibleSelection = false;
            // 筛选弹窗固定有五个左栏和四个右栏选项，底部有两枚独立按钮。
            if (!CanReadCatalog(game)) return null;
            int leftEdge = CatalogFilterShade(game, 220, 336), rightEdge = CatalogFilterShade(game, 1680, 750);
            if (leftEdge < 218 || leftEdge - CatalogFilterShade(game, 199, 336) < 48 ||
                rightEdge < 178 || rightEdge - CatalogFilterShade(game, 1725, 750) < 36 ||
                CatalogFilterShade(game, 1015, 870) < 160 || CatalogFilterShade(game, 1224, 875) > 105 ||
                CatalogFilterShade(game, 1562, 871) > 105)
                return null;

            int known = 0, selected = 0;
            for (int row = 0; row < 5; row++)
            {
                int y = 385 + row * 65;
                for (int column = 0; column < (row == 4 ? 1 : 2); column++)
                {
                    bool? option = ReadCatalogFilterOption(game, 927 + column * 503, y);
                    if (option.HasValue) known++;
                    if (option == true) selected++;
                }
            }
            visibleSelection = selected > 0;
            return known == 9 && selected <= 1 ? (bool?)visibleSelection : null;
        }

        private static int CatalogFilterShade(Bitmap game, int x, int y)
        {
            return (game.GetPixel(x, y).R + game.GetPixel(x - 4, y).R + game.GetPixel(x + 4, y).R +
                game.GetPixel(x, y - 3).R + game.GetPixel(x, y + 3).R) / 5;
        }

        private static bool? ReadCatalogFilterOption(Bitmap game, int x, int y)
        {
            int neutral = 0, blue = 0;
            for (int dy = -6; dy <= 6; dy += 6)
            {
                Color center = game.GetPixel(x, y + dy);
                int low = Math.Min(center.R, Math.Min(center.G, center.B));
                int high = Math.Max(center.R, Math.Max(center.G, center.B));
                if (low >= 178 && high <= 220 && high - low <= 8) neutral++;
                if (center.B - center.R >= 24 && center.B - center.G >= 10) blue++;
            }
            if (blue >= 2) return true;
            if (neutral == 3 && game.GetPixel(x + 18, y).R >= 230) return false;
            return null;
        }

        internal static bool? ParseCatalogFilterCount(IEnumerable<string> lines)
        {
            if (lines == null) return null;
            var states = new HashSet<bool>();
            foreach (string line in lines)
            {
                if (string.IsNullOrWhiteSpace(line)) continue;
                string text = Compact(line).TrimEnd('《', '〈', '<', '·', '.');
                if (text.StartsWith("主元素属性", StringComparison.Ordinal)) text = text.Substring("主元素属性".Length);
                if (text == "0/1") states.Add(false);
                else if (text == "1/1") states.Add(true);
            }
            return states.Count == 1 ? (bool?)states.First() : null;
        }

        internal static bool HasTaskButton(Bitmap game)
        {
            return IsProfile(game) && HasText(game, new Rectangle(1259, 60, 50, 57), "任务");
        }

        internal static bool HasCatalogButton(Bitmap game)
        {
            return IsProfile(game) && ReadRegion(game, ProfileCatalog, 2).Select(MenuLabel).Any(text => text == "星临图志");
        }

        internal static bool HasHomeButton(Bitmap game)
        {
            return IsProfile(game) && ReadRegion(game, ProfileHome, 2, WhiteText).Select(MenuLabel).Any(text => text == "家园");
        }

        internal static bool IsHomeEntry(Bitmap game)
        {
            return HasText(game, Prompt, "是否要进入家园") && HasText(game, PromptConfirm, "确认");
        }

        internal static bool IsHomeExit(Bitmap game)
        {
            return HasText(game, Prompt, "是否要离开家园") && HasText(game, PromptConfirm, "确认");
        }

        internal static bool CanCancelHomePrompt(Bitmap game)
        {
            return (IsHomeEntry(game) || IsHomeExit(game)) && HasText(game, new Rectangle(904, 641, 116, 43), "取消");
        }

        internal static bool CanLeaveHome(Bitmap game)
        {
            return IsOwnHome(game) && HasText(game, new Rectangle(1737, 786, 92, 34), "离开家园");
        }

        internal static bool IsWorldHud(Bitmap game)
        {
            if (!IsHud(game)) return false;
            if (HasText(game, new Rectangle(1737, 742, 93, 49), "星结奇波")) return true;
            return ReadRegion(game, new Rectangle(1660, 534, 228, 379), 2).Select(Compact).Any(text =>
                text.Contains("星结奇波") || text.Contains("开启骑乘轮盘") || text.Contains("退出骑乘"));
        }

        internal static int? ReadStarLevel(Bitmap game)
        {
            return IsProfile(game) ? FindBadgeLevel(ReadRegion(game, ProfileLevel, 3), true) : null;
        }

        internal static bool IsOwnHome(Bitmap game)
        {
            return IsHud(game) &&
                ReadRegion(game, HomeCaption, 2, WhiteText).Select(Compact).Any(text => text.EndsWith("的家园", StringComparison.Ordinal)) &&
                HasText(game, HomeManagement, "家园中枢");
        }

        internal static int? ReadHomeLevel(Bitmap game)
        {
            if (!IsOwnHome(game)) return null;
            return FindBadgeLevel(ReadRegion(game, HomeBadge, 4, HomeLevelText), false) ??
                FindBadgeLevel(ReadRegion(game, new Rectangle(319, 36, 34, 32), 4), false);
        }

        internal static string[] ReadTrackedTasks(Bitmap game)
        {
            return IsHud(game) ? ReadRegion(game, TaskTracker, 2, TaskText) : new string[0];
        }

        internal static MainStoryProgress ReadMainStory(Bitmap game)
        {
            if (!IsTasks(game) || !IsStoryTab(game)) return null;
            string title = TaskLines(ReadRegion(game, StoryTitle, 2)).Select(Compact).FirstOrDefault();
            if (title == null)
                return HasText(game, new Rectangle(864, 503, 193, 49), "暂无该类型的任务") ?
                    new MainStoryProgress(MainStoryProgress.NoTask, null) : null;
            string objective = TaskLines(ReadRegion(game, StoryGoal, 2)).Select(Compact).FirstOrDefault();
            if (objective == "追踪" || objective == "取消追踪" || objective == "前往" || objective == "继续任务")
                objective = null;
            using (var excerpt = new Bitmap(StoryTitle.Width, StoryTitle.Height + StoryGoal.Height))
            using (var encoded = new MemoryStream())
            {
                using (Graphics graphics = Graphics.FromImage(excerpt))
                {
                    graphics.DrawImage(game, new Rectangle(Point.Empty, StoryTitle.Size), StoryTitle, GraphicsUnit.Pixel);
                    graphics.DrawImage(game, new Rectangle(0, StoryTitle.Height, StoryGoal.Width, StoryGoal.Height), StoryGoal, GraphicsUnit.Pixel);
                }
                excerpt.Save(encoded, ImageFormat.Png);
                return new MainStoryProgress(title, objective, encoded.ToArray());
            }
        }

        internal static string MatchTrackedObjective(string title, string[] lines)
        {
            for (int i = 0; i + 1 < lines.Length; i++)
            {
                if (Compact(lines[i]).Trim('◆', '♦', '◇', '·', '.') != title) continue;
                string line = Compact(lines[i + 1]).TrimEnd('v', 'V');
                string objective = line.TrimStart('◆', '♦', '◇', '·', '.');
                if (Regex.IsMatch(objective, @"^9?星识等级[需须要]*达到[0-9]{1,3}级$"))
                    return objective.TrimStart('9');
                if (line != objective && TaskLines(new[] { objective }).Any()) return objective;
            }
            return null;
        }

        private static bool HasText(Bitmap game, Rectangle area, string expected, int scale = 2,
            Func<int, int, int, bool> foreground = null)
        {
            return ReadRegion(game, area, scale, foreground).Select(Compact).Any(text => text.TrimEnd('?', '。') == expected);
        }

        private static string MenuLabel(string text)
        {
            return Compact(text).Trim('·', '.', '◆', '♦', '、', '\'', '`');
        }

        internal static int? FindBadgeLevel(IEnumerable<string> lines, bool menu)
        {
            Regex pattern = menu ? MenuLevel : BadgeLevel;
            var found = new HashSet<int>();
            foreach (string line in lines)
            {
                Match match = pattern.Match(Compact(line));
                if (match.Success) found.Add(int.Parse(match.Groups[1].Value, CultureInfo.InvariantCulture));
            }
            return found.Count == 1 && MapToolState.IsLevel(found.First()) ? (int?)found.First() : null;
        }

        private static string Compact(string text)
        {
            return Regex.Replace(text.Normalize(NormalizationForm.FormKC), @"\s+", "");
        }

        private static string CleanTask(string text)
        {
            string compact = Regex.Replace(text, @"(?<=[\p{IsCJKUnifiedIdeographs}])\s+(?=[\p{IsCJKUnifiedIdeographs}])", "");
            compact = Regex.Replace(compact, @"\s*([、，。：！？])\s*", "$1");
            return compact.Trim(' ', '.', '·', '．', '`', '|', '、');
        }

        private static IEnumerable<string> TaskLines(IEnumerable<string> lines)
        {
            return lines.Select(CleanTask).Where(text => Regex.Matches(text, @"[\p{IsCJKUnifiedIdeographs}]").Count >= 2).Distinct();
        }

        private static bool WhiteText(int red, int green, int blue)
        {
            int low = Math.Min(red, Math.Min(green, blue)), high = Math.Max(red, Math.Max(green, blue));
            return low > 170 && high - low < 75;
        }

        private static bool TaskText(int red, int green, int blue)
        {
            return WhiteText(red, green, blue) || TaskTitleText(red, green, blue);
        }

        private static bool TaskTitleText(int red, int green, int blue)
        {
            return (red >= 175 && green >= 110 && blue + 45 < green && blue + 55 < red) ||
                (red < 125 && green > 145 && blue > 175 && blue - green < 90);
        }

        private static bool HomeLevelText(int red, int green, int blue)
        {
            return green < 147 && red - green >= 38 && green - blue >= 10;
        }

        private static string[] ReadRegion(Bitmap game, Rectangle area, int scale, Func<int, int, int, bool> foreground = null)
        {
            if (foreground != null)
            {
                using (Bitmap crop = game.Clone(area, PixelFormat.Format24bppRgb))
                {
                    ApplyTextMask(crop, foreground);
                    return ReadRegion(crop, new Rectangle(Point.Empty, crop.Size), scale);
                }
            }
            using (var enlarged = new Bitmap(area.Width * scale, area.Height * scale))
            using (Graphics graphics = Graphics.FromImage(enlarged))
            {
                graphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
                graphics.PixelOffsetMode = PixelOffsetMode.HighQuality;
                graphics.DrawImage(game, new Rectangle(Point.Empty, enlarged.Size), area, GraphicsUnit.Pixel);
                return Read(enlarged);
            }
        }

        private static string[][] ReadRegions(Bitmap game, Rectangle[] areas, int scale, Func<int, int, int, bool> foreground = null)
        {
            if (areas.Length == 0) return new string[0][];
            const int padding = 12;
            var placed = new Rectangle[areas.Length];
            int height = padding;
            for (int i = 0; i < areas.Length; i++)
            {
                placed[i] = new Rectangle(padding, height, areas[i].Width * scale, areas[i].Height * scale);
                height = placed[i].Bottom + padding * 2;
            }
            int width = placed.Max(area => area.Right) + padding;
            using (var stacked = new Bitmap(width, height))
            {
                using (Graphics graphics = Graphics.FromImage(stacked))
                {
                    graphics.Clear(Color.White);
                    graphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    graphics.PixelOffsetMode = PixelOffsetMode.HighQuality;
                    for (int i = 0; i < areas.Length; i++)
                    {
                        if (foreground == null)
                        {
                            graphics.DrawImage(game, placed[i], areas[i], GraphicsUnit.Pixel);
                            continue;
                        }
                        using (Bitmap crop = game.Clone(areas[i], PixelFormat.Format24bppRgb))
                        {
                            ApplyTextMask(crop, foreground);
                            graphics.DrawImage(crop, placed[i], new Rectangle(Point.Empty, crop.Size), GraphicsUnit.Pixel);
                        }
                    }
                }
                return Recognize(stacked, lines => AssignOcrLines(lines, placed));
            }
        }

        private static string[][] AssignOcrLines(IEnumerable lines, Rectangle[] placed)
        {
            Type lineType = WinRt("Windows.Media.Ocr.OcrLine", "Windows.Media");
            Type wordType = WinRt("Windows.Media.Ocr.OcrWord", "Windows.Media");
            var result = placed.Select(area => new List<string>()).ToArray();
            PropertyInfo wordsProperty = lineType.GetProperty("Words");
            PropertyInfo wordText = wordType.GetProperty("Text");
            PropertyInfo boundsProperty = wordType.GetProperty("BoundingRect");
            PropertyInfo top = boundsProperty.PropertyType.GetProperty("Y");
            PropertyInfo height = boundsProperty.PropertyType.GetProperty("Height");
            if (top == null || height == null) return result.Select(crop => crop.ToArray()).ToArray();
            foreach (object line in lines)
            {
                var wordsByCrop = new List<string>[placed.Length];
                foreach (object word in (IEnumerable)wordsProperty.GetValue(line, null))
                {
                    object bounds = boundsProperty.GetValue(word, null);
                    double center = Convert.ToDouble(top.GetValue(bounds, null)) +
                        Convert.ToDouble(height.GetValue(bounds, null)) / 2;
                    int crop = Array.FindIndex(placed, area => center >= area.Top && center < area.Bottom);
                    if (crop < 0) continue;
                    if (wordsByCrop[crop] == null) wordsByCrop[crop] = new List<string>();
                    wordsByCrop[crop].Add((string)wordText.GetValue(word, null));
                }
                for (int i = 0; i < wordsByCrop.Length; i++)
                    if (wordsByCrop[i] != null) result[i].Add(string.Join(" ", wordsByCrop[i]));
            }
            return result.Select(crop => crop.ToArray()).ToArray();
        }

        private static void ApplyTextMask(Bitmap crop, Func<int, int, int, bool> foreground)
        {
            byte[] source = Pixels.ReadBgr(crop);
            int rowSize = crop.Width * 3;
            var row = new byte[rowSize];
            BitmapData data = crop.LockBits(new Rectangle(Point.Empty, crop.Size), ImageLockMode.WriteOnly, PixelFormat.Format24bppRgb);
            try
            {
                for (int y = 0; y < crop.Height; y++)
                {
                    for (int x = 0; x < rowSize; x += 3)
                    {
                        int index = y * rowSize + x;
                        byte ink = foreground(source[index + 2], source[index + 1], source[index]) ? (byte)0 : (byte)255;
                        row[x] = row[x + 1] = row[x + 2] = ink;
                    }
                    Marshal.Copy(row, 0, IntPtr.Add(data.Scan0, y * data.Stride), rowSize);
                }
            }
            finally { crop.UnlockBits(data); }
        }

        internal static string[] Read(Bitmap screenshot)
        {
            return Recognize(screenshot, lines =>
            {
                PropertyInfo lineText = WinRt("Windows.Media.Ocr.OcrLine", "Windows.Media").GetProperty("Text");
                return lines.Cast<object>().Select(line => (string)lineText.GetValue(line, null)).ToArray();
            });
        }

        internal static RecognitionState CheckChineseOcr()
        {
            try
            {
                return CreateChineseOcr(WinRt("Windows.Media.Ocr.OcrEngine", "Windows.Media")) != null ?
                    RecognitionState.Ready : RecognitionState.Missing;
            }
            catch (Exception error)
            {
                System.Diagnostics.Trace.TraceWarning("无法核对简体中文文字识别。{0}", error.GetBaseException().Message);
                return RecognitionState.Unavailable;
            }
        }

        private static object CreateChineseOcr(Type engineType)
        {
            Type language = WinRt("Windows.Globalization.Language", "Windows.Globalization");
            return engineType.GetMethod("TryCreateFromLanguage").Invoke(null, new[] { Activator.CreateInstance(language, "zh-Hans") });
        }

        private static T Recognize<T>(Bitmap screenshot, Func<IEnumerable, T> readLines, bool fastBitmap = false)
        {
            // 延迟加载系统识别组件，使一次识别失败也能继续使用地图。
            Type engineType = WinRt("Windows.Media.Ocr.OcrEngine", "Windows.Media");
            Type decoderType = WinRt("Windows.Graphics.Imaging.BitmapDecoder", "Windows.Graphics");
            Type streamType = WinRt("Windows.Storage.Streams.IRandomAccessStream", "Windows.Storage");
            Type bitmapType = WinRt("Windows.Graphics.Imaging.SoftwareBitmap", "Windows.Graphics");
            Type pixel = WinRt("Windows.Graphics.Imaging.BitmapPixelFormat", "Windows.Graphics");
            Type alpha = WinRt("Windows.Graphics.Imaging.BitmapAlphaMode", "Windows.Graphics");
            Type resultType = WinRt("Windows.Media.Ocr.OcrResult", "Windows.Media");
            Type streams = Type.GetType("System.IO.WindowsRuntimeStreamExtensions" + Runtime, true);
            MethodInfo asTask = Type.GetType("System.WindowsRuntimeSystemExtensions" + Runtime, true).GetMethods().Single(method =>
                method.Name == "AsTask" && method.GetParameters().Length == 1 && method.GetParameters()[0].ParameterType.Name == "IAsyncOperation`1");
            object engine = CreateChineseOcr(engineType);
            if (engine == null) throw new NotSupportedException("简体中文识别尚未就绪。重新点击读取或扫描可以安装组件。");
            using (var png = new MemoryStream())
            {
                screenshot.Save(png, fastBitmap ? ImageFormat.Bmp : ImageFormat.Png);
                png.Position = 0;
                using (var randomAccess = (IDisposable)streams.GetMethod("AsRandomAccessStream").Invoke(null, new object[] { png }))
                {
                    object open = decoderType.GetMethod("CreateAsync", new[] { streamType }).Invoke(null, new object[] { randomAccess });
                    object decoder = Complete(asTask, open, decoderType);
                    object decode = decoderType.GetMethod("GetSoftwareBitmapAsync", new[] { pixel, alpha }).Invoke(decoder,
                        new[] { Enum.Parse(pixel, "Bgra8"), Enum.Parse(alpha, "Premultiplied") });
                    using (var bitmap = (IDisposable)Complete(asTask, decode, bitmapType))
                    {
                        object operation = engineType.GetMethod("RecognizeAsync").Invoke(engine, new object[] { bitmap });
                        object result = Complete(asTask, operation, resultType);
                        return readLines((IEnumerable)resultType.GetProperty("Lines").GetValue(result, null));
                    }
                }
            }
        }

        private static Type WinRt(string name, string assembly)
        {
            return Type.GetType(name + ", " + assembly + ", ContentType=WindowsRuntime", true);
        }

        private static object Complete(MethodInfo asTask, object operation, Type result)
        {
            var task = (Task)asTask.MakeGenericMethod(result).Invoke(null, new[] { operation });
            task.GetAwaiter().GetResult();
            return task.GetType().GetProperty("Result").GetValue(task, null);
        }
    }
}
