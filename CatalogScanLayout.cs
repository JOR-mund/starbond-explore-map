using System;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace StarbondMap
{
    internal sealed class CatalogCardFrame
    {
        internal readonly ChipoSpecies Species;
        internal readonly int Slot;
        internal readonly Point ClickPoint;
        internal readonly bool? Undiscovered;

        internal CatalogCardFrame(ChipoSpecies species, int slot, Point clickPoint, bool? undiscovered)
        {
            Species = species;
            Slot = slot;
            ClickPoint = clickPoint;
            Undiscovered = undiscovered;
        }
    }

    internal sealed class CatalogListFrame
    {
        internal readonly int Offset;
        internal readonly CatalogCardFrame[] Cards;

        internal CatalogListFrame(int offset, CatalogCardFrame[] cards)
        {
            Offset = offset;
            Cards = cards;
        }
    }

    internal static partial class ScreenText
    {
        private static readonly int[] CatalogCardLeft = { 139, 380, 621, 862, 1103, 1344, 1584 };
        private static readonly int[] CatalogCardTop = { 142, 425, 708 };
        private static readonly Rectangle CatalogDetailTitle = new Rectangle(86, 227, 194, 50);
        private static readonly Rectangle CatalogDetailNumber = new Rectangle(90, 226, 91, 45);
        private static readonly Rectangle CatalogDetailNumberRetry = new Rectangle(89, 224, 113, 48);
        private static readonly Rectangle CatalogDetailNumberOnly = new Rectangle(93, 228, 104, 46);
        private static readonly Rectangle CatalogDetailFullTitle = new Rectangle(85, 220, 280, 61);
        private static readonly Rectangle CatalogRewardCount = new Rectangle(1587, 744, 192, 35);
        private static readonly Rectangle CatalogRewardText = new Rectangle(1608, 745, 165, 32);
        private static readonly Rectangle CatalogRewardLine = new Rectangle(1341, 738, 440, 48);
        private static readonly Rectangle CatalogRewardBadge = new Rectangle(1604, 747, 174, 28);
        private const int CatalogPageSize = 21;
        private static readonly Regex CatalogNumber = new Regex(
            @"^[N丶乁](?:[O0]|\(\))[.,:·。、，]*([0-9IO]{1,3})([ABC]?)(?=$|[.,:·。、，\p{IsCJKUnifiedIdeographs}])",
            RegexOptions.CultureInvariant);
        private static readonly Regex CatalogRemaining = new Regex(
            @"(?:还可|还有|剩余|(?<!不)可)(?:获取|领取|获得)?[:]?(?<count>[0-9]{1,2})次(?:数)?(?:星结)?奖励|" +
            @"(?:星结)?奖励(?:获取|领取)?(?:次数)?(?:还可(?:获取|领取)|剩余)[:]?(?<count>[0-9]{1,2})(?![0-9])次?|" +
            @"剩余(?:星结)?奖励(?:获取|领取)?次数[:]?(?<count>[0-9]{1,2})(?![0-9])",
            RegexOptions.CultureInvariant);
        private static readonly Regex CatalogRewardsComplete = new Regex(
            @"^(?:已领完|已领满)$|(?:星结)?奖励已(?:领完|领满|领取完毕|获取完毕|全部领取|领取全部)|" +
            @"已(?:领完(?:全部)?|领满|领取全部|全部领取|获取全部)(?:星结)?奖励|" +
            @"(?:星结奖励|星结|奖励)(?:领取|获取)?次数(?:已满|已达到?上限)",
            RegexOptions.CultureInvariant);
        private static readonly Regex CatalogRewardBadgeCount = new Regex(
            @"^还可[\p{IsCJKUnifiedIdeographs}]{0,2}(?<count>[1-5])次数?奖(?:励|0)?$", RegexOptions.CultureInvariant);

        internal static CatalogListFrame ReadCatalogList(Bitmap game, ChipoSpecies[] catalog, IDictionary<string, int> indexes)
        {
            if (!CanReadCatalog(game) || ReadCatalogPage(game) != AccountPage.CatalogList) return null;
            var pages = new Dictionary<int, List<CatalogCardFrame>>();
            for (int slot = 0; slot < CatalogPageSize; slot++)
            {
                Point origin = CatalogCardOrigin(slot);
                foreach (string number in ReadCatalogNumbers(game, origin))
                {
                    int index;
                    if (!indexes.TryGetValue(number, out index) || index < slot || index >= catalog.Length ||
                        catalog[index].Number != number) continue;
                    int offset = index - slot;
                    if (offset % CatalogPageSize != 0) continue;
                    List<CatalogCardFrame> cards;
                    if (!pages.TryGetValue(offset, out cards)) pages.Add(offset, cards = new List<CatalogCardFrame>());
                    cards.Add(new CatalogCardFrame(catalog[index], slot, new Point(origin.X + 86, origin.Y + 115),
                        ReadCatalogSilhouette(game, origin)));
                }
            }

            var best = pages.OrderByDescending(page => page.Value.Count).Take(2).ToArray();
            if (best.Length == 0 || best[0].Value.Count < 2 ||
                (best.Length == 2 && best[0].Value.Count == best[1].Value.Count)) return null;
            return new CatalogListFrame(best[0].Key, best[0].Value.ToArray());
        }

        internal static ScannedChipo ReadCatalogReward(Bitmap game, ChipoSpecies entry, bool retrying = false, bool confirming = false)
        {
            if (entry == null || !CanReadCatalog(game) || !IsCatalogInformation(game)) return null;
            Rectangle reward = confirming ? CatalogRewardText : CatalogRewardCount;
            string[][] regions = ReadRegions(game, new[] { CatalogDetailTitle, reward }, 3);
            if (!HasCatalogDetailTitle(game, entry, regions[0], retrying)) return null;

            int? remaining = ParseCatalogRemaining(regions[1]);
            if (!remaining.HasValue)
            {
                string[] count = ReadRegion(game, reward, 3);
                remaining = ParseCatalogRemaining(count);
                if (!remaining.HasValue && HasCatalogRewardBadge(game))
                    remaining = ParseCatalogRewardBadge(regions[1].Concat(count).Concat(ReadRegion(game,
                        confirming ? CatalogRewardText : CatalogRewardBadge, 5, RewardBadgeText)));
                if (!remaining.HasValue && ParseCatalogRemaining(ReadRegion(game, CatalogRewardLine, 2)) == 0)
                    remaining = 0;
            }
            return remaining.HasValue ? ScannerProgress.Create(entry, remaining == 0 ? "completed" : "remaining", remaining) : null;
        }

        private static bool HasCatalogDetailTitle(Bitmap game, ChipoSpecies entry, string[] batched, bool retrying)
        {
            string number = entry.Number;
            if (CatalogTitleMatches(batched, number) || CatalogTitleMatches(ReadRegion(game, CatalogDetailTitle, 3), number))
                return true;

            // 编号裁区可能截掉末尾数字。回退时先用完整标题核对奇波名称。
            string[] full = ReadRegion(game, CatalogDetailFullTitle, 4);
            string name = Compact(entry.Name);
            if (!full.Any(line => Compact(line).TrimEnd('。', '.', '，', ',', '；').EndsWith(name, StringComparison.Ordinal)))
                return false;
            return CatalogTitleMatches(full, number) ||
                CatalogTitleMatches(ReadRegion(game, CatalogDetailTitle, 4, CatalogNumberInk), number) ||
                CatalogTitleMatches(ReadRegion(game, CatalogDetailNumberOnly, 4, CatalogNumberInk), number) ||
                CatalogTitleMatches(ReadRegion(game, CatalogDetailNumber, 4, CatalogNumberInk), number) ||
                (retrying && CatalogTitleMatches(ReadRegion(game, CatalogDetailNumberRetry, 4, CatalogNumberInk), number));
        }

        private static bool HasCatalogRewardBadge(Bitmap game)
        {
            return IsRewardBadgeGold(game.GetPixel(1604, 752)) && IsRewardBadgeGold(game.GetPixel(1604, 772)) &&
                IsRewardBadgeGold(game.GetPixel(1757, 749)) && IsRewardBadgeGold(game.GetPixel(1757, 772));
        }

        private static bool IsRewardBadgeGold(Color color)
        {
            return color.R >= 211 && color.G >= 165 && color.R - color.G >= 20 && color.G - color.B >= 39;
        }

        private static bool RewardBadgeText(int red, int green, int blue) { return red > 215 && blue >= 184; }

        internal static int? ParseCatalogRewardBadge(IEnumerable<string> lines)
        {
            var counts = new HashSet<int>();
            foreach (string line in lines)
            {
                Match match = CatalogRewardBadgeCount.Match(Compact(line).Trim('《', '〈', '，', ',', '。', '.'));
                if (match.Success) counts.Add(int.Parse(match.Groups["count"].Value, CultureInfo.InvariantCulture));
            }
            return counts.Count == 1 ? (int?)counts.First() : null;
        }

        private static bool CatalogTitleMatches(IEnumerable<string> lines, string expected)
        {
            string[] numbers = lines.Select(ParseCatalogNumber).Where(value => value != null).Distinct().ToArray();
            return numbers.Length == 1 && numbers[0] == expected;
        }

        internal static string ParseCatalogNumber(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return null;
            Match match = CatalogNumber.Match(Compact(text).ToUpperInvariant());
            if (!match.Success) return null;
            string digits = match.Groups[1].Value.Replace('I', '1').Replace('O', '0');
            return ScannerProgress.NormalizeNumber("NO." + digits + match.Groups[2].Value);
        }

        internal static int? ParseCatalogRemaining(IEnumerable<string> lines)
        {
            if (lines == null) return null;
            string text = string.Concat(lines.Where(line => !string.IsNullOrWhiteSpace(line)).Select(Compact))
                .Trim('。', '.', '，', ',', '!', '！');
            var counts = new HashSet<int>();
            if (CatalogRewardsComplete.IsMatch(text)) counts.Add(0);
            foreach (Match match in CatalogRemaining.Matches(text))
            {
                int count = int.Parse(match.Groups["count"].Value, CultureInfo.InvariantCulture);
                if (count > MapToolState.RewardGoal) return null;
                counts.Add(count);
            }
            return counts.Count == 1 ? (int?)counts.First() : null;
        }

        private static bool CanReadCatalog(Bitmap game)
        {
            return game != null && game.Width == GameWindow.ExpectedClient.Width && game.Height >= 900;
        }

        private static Point CatalogCardOrigin(int slot)
        {
            return new Point(CatalogCardLeft[slot % CatalogCardLeft.Length], CatalogCardTop[slot / CatalogCardLeft.Length]);
        }

        private static IEnumerable<string> ReadCatalogNumbers(Bitmap game, Point origin)
        {
            return ReadCatalogNumberCrops(game, origin).SelectMany(lines => lines).Select(ParseCatalogNumber)
                .Where(number => number != null).Distinct(StringComparer.Ordinal);
        }

        private static IEnumerable<string[]> ReadCatalogNumberCrops(Bitmap game, Point origin)
        {
            var area = new Rectangle(origin.X + 10, origin.Y + 8, 99, 26);
            yield return ReadRegion(game, area, 3);
            yield return ReadRegion(game, area, 4, CatalogNumberInk);
            yield return ReadRegion(game, new Rectangle(origin.X + 12, origin.Y + 9, 90, 24), 4);
            yield return ReadRegion(game, new Rectangle(origin.X + 10, origin.Y + 6, 108, 30), 2);
        }

        private static bool CatalogNumberInk(int red, int green, int blue)
        {
            return red < 185 && green < 180 && blue < 165;
        }

        private static bool? ReadCatalogSilhouette(Bitmap game, Point origin)
        {
            // 底座的颜色固定，避免把深色奇波的身体误认成剪影。
            int samples = 0, warm = 0, olive = 0;
            for (int y = 162; y <= 186; y += 2)
                for (int x = 48; x <= 124; x += 2)
                {
                    Color color = game.GetPixel(origin.X + x, origin.Y + y);
                    if (color.R - color.G >= 9 && color.R - color.B >= 18) warm++;
                    if (color.G >= color.R && color.G - color.B <= 15 && color.G < 187) olive++;
                    samples++;
                }
            if (warm * 5 >= samples * 3) return false;
            if (warm * 20 <= samples && olive * 2 >= samples) return true;
            return null;
        }
    }
}
