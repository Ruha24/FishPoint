using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Передаём только проверенный номер, счётчик и поля из каталога.
    // Карточка задания не является сигналом поимки или смены водоёма.
    internal sealed class PassCard
    {
        static readonly Regex title=new Regex(
            @"^[MМ]{2}[XХ]{2}V[I1l|І]{2}\s*[/|]?\s*(?:(ЭКСТРА|ОБЫЧНЫЕ|ОБЫЧНЫЙ)\s*[/|]?\s*)?Задание\s*№?\s*(\d{1,2})\b",
            RegexOptions.IgnoreCase);
        static readonly Regex state=new Regex(@"^Выполнено\s+(\d{1,3})\s*(?:из|/)\s*(\d{1,3})(?:\s+шаг\p{L}*)?$",RegexOptions.IgnoreCase);
        static readonly Regex weightState=new Regex(@"^Выполнено\s+([\d.,]+\s*(?:кг|г))\s*(?:из|/)\s*([\d.,]+\s*(?:кг|г))$",RegexOptions.IgnoreCase);
        static readonly Regex mass=new Regex(@"^Масса\s*[:.]?\s*([0-9ЗзОоO]+(?:[.,][0-9ЗзОоO]+)?\s*(?:кг|г))\b",RegexOptions.IgnoreCase);
        static readonly Regex lake=new Regex(@"Водо[её]м\s*:\s*(.+?)(?=\s+(?:Оснастка|Наживка|Приманка)\s*:|$)",RegexOptions.IgnoreCase);
        static readonly Regex rig=new Regex(@"Оснастка\s*:\s*(.+?)(?=\s+(?:Наживка|Приманка)\s*:|$)",RegexOptions.IgnoreCase);
        static readonly Regex bait=new Regex(@"(?:Наживка|Приманка)\s*:\s*(.+)$",RegexOptions.IgnoreCase);
        static readonly Regex length=new Regex(@"Длина\s*:\s*(\d{1,3}(?:[.,]\d)?)\s*см",RegexOptions.IgnoreCase);

        internal static bool Visible(List<Row> rows) {
            return rows.Any(r=>title.IsMatch(r.Text.Trim())) || LargeTitle(rows)!=null;
        }
        static Row LargeTitle(List<Row> rows) {
            // После уменьшения 4K-кадра остаётся читаемой крупная строка цели.
            // Это только ориентир для вырезки. Номер и ветка всё равно обязательны.
            return rows.FirstOrDefault(r=>r.Text.StartsWith("Поймать ",StringComparison.OrdinalIgnoreCase)
                && r.Text.Length>=16 && r.H>=12);
        }

        static string Parse(List<Row> rows) {
            var headers=rows.Where(r=>title.IsMatch(r.Text.Trim())).ToList();
            if(headers.Count!=1) return null;
            var top=headers[0];
            var header=title.Match(top.Text.Trim());
            string branch=header.Groups[1].Value.ToUpperInvariant()=="ЭКСТРА" ? "extra" : "base";
            int number=int.Parse(header.Groups[2].Value);
            if(number<1 || number>(branch=="extra"?42:29)) return null;
            var labels=rows.Where(r=>r.Y>top.Y && r.Text.Trim().Equals("Состояние",StringComparison.OrdinalIgnoreCase)).ToList();
            if(labels.Count!=1) return null;
            var label=labels[0];
            int count=0,goal=0;
            string unit="steps";
            foreach(var r in rows.Where(r=>r.Y>label.Y && r.Y-label.Y<3*label.H && Math.Abs(r.X-label.X)<3*label.H)) {
                string text=r.Text.Trim();
                var m=state.Match(text);
                var w=weightState.Match(text);
                if(m.Success) {
                    count=int.Parse(m.Groups[1].Value);
                    goal=int.Parse(m.Groups[2].Value);
                } else if(w.Success) {
                    count=Reader.ParseGrams(w.Groups[1].Value);
                    goal=Reader.ParseGrams(w.Groups[2].Value);
                    unit="grams";
                } else if(text.Equals("Выполнено",StringComparison.OrdinalIgnoreCase) ||
                          text.Equals("Задание выполнено",StringComparison.OrdinalIgnoreCase)) {
                    count=goal=1;
                    unit="done";
                } else continue;
                break;
            }
            if(count<=0 || count>goal) return null;
            var fields=new List<string>{"pass",branch,number.ToString(),unit,count.ToString(),goal.ToString()};
            foreach(var line in rows.Where(r=>r.Y>label.Y+label.H).OrderBy(r=>r.Y)) {
                var m=mass.Match(line.Text.Trim());
                if(!m.Success) continue;
                int grams=Reader.ParseGrams(m.Groups[1].Value.ToUpperInvariant().Replace('З','3').Replace('О','0').Replace('O','0'));
                if(grams==0) continue;
                var names=rows.Where(r=>r.Y<line.Y && line.Y-r.Y<=2.4*Math.Max(line.H,r.H) &&
                    Math.Abs(r.X-line.X)<1.8*Math.Max(line.H,r.H))
                    .Select(r=>Reader.ExactName(Regex.Replace(r.Text,@"^\s*#\s*\d+\s*","")))
                    .Where(s=>s!="").Distinct().ToList();
                if(names.Count!=1) continue;
                var place=lake.Match(line.Text);
                var slug=place.Success ? WaterTracker.Named(place.Groups[1].Value) : "";
                var setup=GearReader.RigName(rig.Match(line.Text).Groups[1].Value);
                var lure=GearReader.BaitName(bait.Match(line.Text).Groups[1].Value);
                var cm=length.Match(line.Text).Groups[1].Value;
                fields.Add(string.Join("|",names[0],grams.ToString(),slug,setup,lure,cm));
                if(fields.Count>70) return null;
            }
            // Счётчик игры полезен и тогда, когда нужный вид ниже видимой области.
            return string.Join("\t",fields);
        }

        internal static string Read(List<Row> rows,Bitmap frame=null,Reader reader=null) {
            var header=rows.FirstOrDefault(r=>title.IsMatch(r.Text.Trim()));
            bool large=header==null;
            if(large) header=LargeTitle(rows);
            if(header==null) return null;
            // Заголовок привязан к левому краю карточки. На широком экране
            // используем исходное разрешение её области, без второго захвата.
            if(frame!=null && reader!=null && frame.Width>1450 && header.H>=8) {
                double h=large ? header.H*0.68 : header.H;
                var rect=Rectangle.Intersect(new Rectangle(Point.Empty,frame.Size),
                    Rectangle.Ceiling(new RectangleF((float)(header.X-3*h),(float)(header.Y-(large?3.5:1.6)*h),
                        (float)(80*h),(float)(80*h))));
                if(rect.Width>=400 && rect.Height>=160 && rect.Width<frame.Width) {
                    using(var region=frame.Clone(rect,frame.PixelFormat)) {
                        var message=Parse(reader.ReadRows(region));
                        if(message!=null) return message;
                    }
                }
            }
            return Parse(rows);
        }

        string previous, sent;
        DateTime last;
        internal string Confirm(string message,DateTime now) {
            if(message==null || now-last>TimeSpan.FromSeconds(5)) previous=null;
            last=now;
            bool verified=message!=null && previous==message;
            previous=message;
            if(message==null) sent=null;
            if(!verified || sent==message) return null;
            sent=message;
            return message;
        }
    }
}
