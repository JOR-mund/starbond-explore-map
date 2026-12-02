using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;

namespace StarbondMap
{
    internal sealed class CatalogRailCard
    {
        internal readonly ChipoSpecies Species;
        internal readonly int Index, Left;
        internal readonly Point ClickPoint;
        internal readonly bool? Undiscovered;
        internal readonly ulong? NumberSignature;

        internal CatalogRailCard(ChipoSpecies species, int index, int left, Point clickPoint, bool? undiscovered, ulong? numberSignature)
        {
            Species = species;
            Index = index;
            Left = left;
            ClickPoint = clickPoint;
            Undiscovered = undiscovered;
            NumberSignature = numberSignature;
        }
    }

    internal static partial class ScreenText
    {
        private const int RailTop = 880, RailLeft = 338, RailRight = 1590, RailCardWidth = 118;
        private const double RailCardStep = 165.6;

        private struct RailSlot
        {
            internal readonly int Order, Left;
            internal RailSlot(int order, int left) { Order = order; Left = left; }
        }

        internal static CatalogRailCard[] ReadCatalogRail(Bitmap game, ChipoSpecies[] catalog, IDictionary<string, int> indexes)
        {
            if (!CanReadCatalogRail(game) || !IsCatalogInformation(game)) return new CatalogRailCard[0];
            bool[] paper = ReadRailPaper(game);
            int? anchor = FindRailAnchor(paper);
            if (!anchor.HasValue) return new CatalogRailCard[0];

            var fullSlots = new List<RailSlot>();
            int first = (int)Math.Ceiling((RailLeft - anchor.Value) / RailCardStep);
            for (int slot = first; ; slot++)
            {
                int left = anchor.Value + (int)Math.Round(slot * RailCardStep);
                if (left + RailCardWidth > RailRight) break;
                if (!IsFullRailCard(game, paper, left)) continue;
                fullSlots.Add(new RailSlot(slot, left));
            }
            if (fullSlots.Count < 2) return new CatalogRailCard[0];

            Rectangle[] areas = fullSlots.Select(slot => RailNumberLargeCrop(slot.Left)).ToArray();
            string[][] numbers = ReadRegions(game, areas, 4).Select(lines => ParseRailNumbers(lines).ToArray()).ToArray();
            int? start = FindRailStart(catalog, indexes, fullSlots, numbers, Math.Min(3, fullSlots.Count));
            if (!start.HasValue)
            {
                Rectangle[] labels = fullSlots.Select(slot => RailNumberTightCrop(slot.Left)).ToArray();
                string[][] contrasted = ReadRegions(game, labels, 4, RailNumberInk);
                for (int i = 0; i < numbers.Length; i++)
                    numbers[i] = numbers[i].Union(ParseRailNumbers(contrasted[i]), StringComparer.Ordinal).ToArray();
                start = FindRailStart(catalog, indexes, fullSlots, numbers, Math.Min(3, fullSlots.Count));
            }
            bool batched = start.HasValue;
            if (!batched)
            {
                numbers = fullSlots.Select(slot => ReadRailNumbers(game, slot.Left).ToArray()).ToArray();
                start = FindRailStart(catalog, indexes, fullSlots, numbers, 2);
            }
            if (!start.HasValue) return new CatalogRailCard[0];

            var matched = new List<CatalogRailCard>();
            for (int i = 0; i < fullSlots.Count; i++)
            {
                RailSlot slot = fullSlots[i];
                int index = start.Value + slot.Order;
                if (index < 0 || index >= catalog.Length) continue;
                ChipoSpecies species = catalog[index];
                bool confirmed = numbers[i].Contains(species.Number) ||
                    (batched && ReadRailNumbers(game, slot.Left).Contains(species.Number));
                if (confirmed) matched.Add(CreateRailCard(game, species, index, slot.Left, true));
            }
            if (matched.Count >= 3)
            {
                int firstMatch = matched.Min(card => card.Index), lastMatch = matched.Max(card => card.Index);
                foreach (var slot in fullSlots)
                {
                    int index = start.Value + slot.Order;
                    if (index < Math.Max(0, firstMatch - 1) || index > Math.Min(catalog.Length - 1, lastMatch + 1) ||
                        matched.Any(card => card.Index == index)) continue;
                    matched.Add(CreateRailCard(game, catalog[index], index, slot.Left, false));
                }
            }
            return matched.OrderBy(card => card.Index).ToArray();
        }

        private static int? FindRailStart(ChipoSpecies[] catalog, IDictionary<string, int> indexes,
            List<RailSlot> slots, string[][] numbers, int minimum)
        {
            var votes = new Dictionary<int, int>();
            for (int i = 0; i < slots.Count; i++)
                foreach (string number in numbers[i])
                {
                    int index;
                    if (!indexes.TryGetValue(number, out index) || index < 0 || index >= catalog.Length ||
                        catalog[index].Number != number) continue;
                    int start = index - slots[i].Order;
                    int count;
                    votes.TryGetValue(start, out count);
                    votes[start] = count + 1;
                }
            var best = votes.OrderByDescending(row => row.Value).Take(2).ToArray();
            if (best.Length == 0 || best[0].Value < minimum ||
                (best.Length == 2 && best[0].Value == best[1].Value)) return null;
            return best[0].Key;
        }

        private static CatalogRailCard CreateRailCard(Bitmap game, ChipoSpecies species, int index, int left, bool verified)
        {
            return new CatalogRailCard(species, index, left, new Point(left + 57, RailTop + 73),
                ReadRailSilhouette(game, left), verified ? (ulong?)RailNumberSignature(game, left) : null);
        }

        internal static bool IsCatalogRailCard(Bitmap game, CatalogRailCard card, bool signatureOnly = false)
        {
            if (card == null || !CanReadCatalogRail(game) || !IsCatalogInformation(game) ||
                (signatureOnly && !card.NumberSignature.HasValue) || !IsFullRailCard(game, null, card.Left)) return false;
            return (card.NumberSignature.HasValue && card.NumberSignature.Value == RailNumberSignature(game, card.Left)) ||
                (!signatureOnly && ReadRailNumbers(game, card.Left).Contains(card.Species.Number));
        }

        private static ulong RailNumberSignature(Bitmap game, int left)
        {
            unchecked
            {
                ulong signature = 14695981039346656037UL;
                Rectangle area = RailNumberLargeCrop(left);
                for (int y = area.Top; y < area.Bottom; y++)
                    for (int x = area.Left; x < area.Right; x++)
                    {
                        Color color = game.GetPixel(x, y);
                        signature = (signature ^ (RailNumberInk(color.R, color.G, color.B) ? 1UL : 0UL)) * 1099511628211UL;
                    }
                return signature;
            }
        }

        private static bool CanReadCatalogRail(Bitmap game)
        {
            return CanReadCatalog(game) && game.Height > RailTop + 138;
        }

        private static bool[] ReadRailPaper(Bitmap game)
        {
            var paper = new bool[RailRight];
            for (int x = RailLeft - 1; x < RailRight; x++)
                paper[x] = IsRailPaperColumn(game, x);
            return paper;
        }

        private static bool IsRailPaperColumn(Bitmap game, int x)
        {
            int matches = 0;
            for (int y = RailTop + 2; y <= RailTop + 6; y += 2)
                if (IsRailPaper(game.GetPixel(x, y))) matches++;
            return matches >= 2;
        }

        internal static bool IsRailPaper(Color color)
        {
            // 窗口缩放的插值会让卡片纸边比原始画面更亮。
            return color.R >= 230 && color.G >= 225 && color.R >= color.G &&
                color.R - color.B >= 3 && color.R - color.B <= 23;
        }

        private static int? FindRailAnchor(bool[] paper)
        {
            // 已选卡有金色描边。用多张普通卡的纸边找排列，允许该卡的亮底起点偏移。
            var edges = new List<int>();
            for (int x = RailLeft; x + RailCardWidth <= RailRight; x++)
            {
                if (!paper[x] || paper[x - 1]) continue;
                int run = 0;
                for (int offset = 4; offset <= 72; offset += 4)
                    if (paper[x + offset]) run++;
                if (run >= 16) edges.Add(x);
            }
            int? anchor = null;
            int support = 1;
            foreach (int edge in edges)
            {
                int matchingSlots = edges.Select(other => other - edge).Select(distance => new
                {
                    Distance = distance, Slot = (int)Math.Round(distance / RailCardStep)
                }).Where(candidate => Math.Abs(candidate.Distance - candidate.Slot * RailCardStep) <= 3)
                    .Select(candidate => candidate.Slot).Distinct().Count();
                if (matchingSlots <= support) continue;
                anchor = edge;
                support = matchingSlots;
            }
            return anchor;
        }

        private static bool IsFullRailCard(Bitmap game, bool[] paper, int left)
        {
            if (left < RailLeft || left + RailCardWidth > RailRight) return false;
            int header = 0;
            for (int offset = 18; offset <= 74; offset += 4)
                if (paper == null ? IsRailPaperColumn(game, left + offset) : paper[left + offset]) header++;
            if (header < 13) return false;
            int near = 0, far = 0;
            for (int offset = 6; offset <= 20; offset += 7)
                if (IsRailPaper(game.GetPixel(left + offset, RailTop + 138))) near++;
            for (int offset = 94; offset <= 108; offset += 7)
                if (IsRailPaper(game.GetPixel(left + offset, RailTop + 138))) far++;
            return near >= 1 && far >= 1 && near + far >= 4;
        }

        private static IEnumerable<string> ReadRailNumbers(Bitmap game, int left)
        {
            return ParseRailNumbers(ReadRailNumberCrops(game, left).SelectMany(lines => lines));
        }

        private static IEnumerable<string> ParseRailNumbers(IEnumerable<string> lines)
        {
            return lines.Select(line => ParseCatalogNumber(line.Trim().TrimStart('|', '¦')))
                .Where(number => number != null).Distinct(StringComparer.Ordinal);
        }

        private static Rectangle RailNumberLargeCrop(int left)
        {
            return new Rectangle(left + 3, RailTop + 2, 85, 28);
        }

        private static Rectangle RailNumberTightCrop(int left)
        {
            return new Rectangle(left + 6, RailTop + 6, 78, 21);
        }

        private static bool RailNumberInk(int red, int green, int blue)
        {
            return red < 214 && green < 211 && blue < 202;
        }

        private static IEnumerable<string[]> ReadRailNumberCrops(Bitmap game, int left)
        {
            var number = new Rectangle(left + 3, RailTop + 3, 88, 27);
            yield return ReadRegion(game, RailNumberTightCrop(left), 4, RailNumberInk);
            yield return ReadRegion(game, number, 3, CatalogNumberInk);
            yield return ReadRegion(game, RailNumberLargeCrop(left), 4);
            yield return ReadRegion(game, number, 2);
            yield return ReadRegion(game, new Rectangle(left + 4, RailTop + 4, 87, 24), 3);
            yield return ReadRegion(game, new Rectangle(left + 4, RailTop + 6, 78, 20), 4, CatalogNumberInk);
            yield return ReadRegion(game, new Rectangle(left + 7, RailTop + 6, 94, 19), 4);
        }

        private static bool? ReadRailSilhouette(Bitmap game, int left)
        {
            int samples = 0, warm = 0, olive = 0;
            for (int y = 108; y <= 124; y += 2)
                for (int x = 31; x <= 81; x += 2)
                {
                    Color color = game.GetPixel(left + x, RailTop + y);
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
