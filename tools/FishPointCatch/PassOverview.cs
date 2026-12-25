using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Обе ветки имеют цветную полосу с двумя счётчиками. Координаты
    // определяются по самой полосе, а не по разрешению рабочего стола.
    internal static class PassOverview
    {
        static readonly Regex counters=new Regex(
            @"(?<!\d)(\d{1,2})\s*/\s*(55|90)\b[^\d/]{0,12}(\d{1,2})\s*/\s*(7|11)\b");

        static bool Near(Color c,int r,int g,int b) {
            return Math.Abs(c.R-r)<10 && Math.Abs(c.G-g)<10 && Math.Abs(c.B-b)<10;
        }

        static int Branch(Color c) {
            return Near(c,159,54,54)?1:Near(c,35,87,125)?2:0;
        }

        static int Cost(Color c) {
            return Near(c,140,134,255)?1:Near(c,199,113,206)?2:Near(c,255,145,27)?3:0;
        }

        internal static Rectangle Banner(Bitmap image,out int branch) {
            branch=0;
            // Пустая горизонтальная полоса между заголовком и подарками.
            for(int y=12;y<image.Height/2+12 && y<image.Height;y+=12) {
                for(int x=0;x<image.Width;x+=24) {
                    int kind=Branch(image.GetPixel(x,y));
                    if(kind==0) continue;
                    int start=x;
                    while(x<image.Width && Branch(image.GetPixel(x,y))==kind) x+=24;
                    if(x-start<400) continue;
                    int left=start,right=x-24;
                    while(left>0 && Branch(image.GetPixel(left-1,y))==kind) left--;
                    while(right+1<image.Width && Branch(image.GetPixel(right+1,y))==kind) right++;
                    int width=right-left+1;
                    int mid=left+width/100,top=y,bottom=y;
                    while(top>0 && Branch(image.GetPixel(mid,top-1))==kind) top--;
                    while(bottom+1<image.Height && Branch(image.GetPixel(mid,bottom+1))==kind) bottom++;
                    double ratio=(bottom-top+1.0)/width;
                    if(ratio<0.124 || ratio>0.15) continue;
                    branch=kind;
                    return Rectangle.FromLTRB(left,top,right+1,bottom+1);
                }
            }
            return Rectangle.Empty;
        }

        static string Scores(List<Row> rows,Rectangle area,int branch) {
            var parts=rows.Where(r=>area.Contains((int)(r.X+r.W/2),(int)(r.Y+r.H/2))).OrderBy(r=>r.X);
            var text=string.Join(" ",parts.Select(r=>r.Text)).Replace('З','3').Replace('з','3');
            var match=counters.Match(text);
            if(!match.Success || match.Groups[2].Value!=(branch==1?"90":"55")
                || match.Groups[4].Value!=(branch==1?"11":"7")) return null;
            return string.Join("\t","season",branch==1?"extra":"base",match.Groups[1].Value,
                match.Groups[2].Value,match.Groups[3].Value,match.Groups[4].Value);
        }

        internal static string Read(List<Row> rows,Bitmap image,Reader reader,PassScan.Page page=null) {
            int branch;
            var bar=Banner(image,out branch);
            if(bar.IsEmpty) return null;
            var numbers=new Rectangle(bar.X+bar.Width/2,bar.Y,bar.Width/2,bar.Height/2);
            string message=Scores(rows,numbers,branch);
            if(message==null) {
                using(var region=image.Clone(bar,image.PixelFormat)) {
                    // При дробном масштабировании OCR иногда теряет один
                    // из счётчиков. Перечитываем полосу в другом масштабе.
                    foreach(int width in new[]{933,930,1200}) {
                        using(var normal=new Bitmap(region,width,width*125/930)) {
                            var area=new Rectangle(width/2,0,width/2,normal.Height/2);
                            message=Scores(reader.ReadRows(normal),area,branch);
                            if(message!=null) break;
                        }
                    }
                }
            }
            if(message==null) return null;
            if(page!=null) {
                page.Bar=bar;
                page.Branch=branch;
                page.Score=int.Parse(message.Split('\t')[2]);
            }
            var tasks=Tasks(image,bar,reader,page);
            return tasks.Count==0 ? message : message+"\t"+string.Join("\t",tasks);
        }

        static bool Green(Color c) {
            return c.G>145 && c.G-c.R>40 && c.G-c.B>60;
        }

        // Зелёная галочка подтверждает выполнение. Длину дуги передаём
        // только для частичного счётчика видов. Вес по ней не определяем.
        internal static int Progress(Bitmap image,int x,int y,double scale) {
            int arc=0,check=0,offArc=0;
            for(int i=0;i<180;i++) {
                double a=(i+0.5)*Math.PI/90;
                if(Green(image.GetPixel(x+(int)Math.Round(22*scale*Math.Sin(a)),
                                       y-(int)Math.Round(22*scale*Math.Cos(a))))) arc++;
            }
            for(int i=10;i<=20;i+=2)
                for(int j=10;j<=20;j+=2)
                    if(Green(image.GetPixel(x+(int)Math.Round(i*scale),y+(int)Math.Round(j*scale)))) {
                        check++;
                        // Сама дуга радиуса 22 проходит через область галочки.
                        int radius2=i*i+j*j;
                        if(radius2<=18*18 || radius2>=26*26) offArc++;
                    }
            if(arc>=150 && check>=10 && (arc>=175 || offArc>=2)) return 180;
            return arc>=6 && arc<175 ? arc : 0;
        }

        static List<string> Tasks(Bitmap image,Rectangle bar,Reader reader,PassScan.Page page) {
            var result=new List<string>();
            double scale=bar.Width/930.0;
            int x=bar.Right+(int)Math.Round(50*scale);
            if(x+80*scale>=image.Width) return result;
            var badges=new List<Rectangle>();
            var costs=new List<int>();
            var progress=new List<int>();
            // Ищем цветной край каждой полностью видимой строки. Номер в
            // круге читается независимо от порядка и прокрутки списка.
            for(int y=bar.Bottom;y<image.Height && badges.Count<32;y++) {
                int cost=Cost(image.GetPixel(x,y));
                if(cost==0) continue;
                int top=y;
                while(y<image.Height && Cost(image.GetPixel(x,y))==cost) y++;
                if(y-top<61*scale || y-top>71*scale) continue;
                int left=x;
                while(left>0 && x-left<10*scale && Cost(image.GetPixel(left-1,top+5))==cost) left--;
                int cx=left+(int)Math.Round(40.5*scale),cy=(top+y)/2;
                int radius=(int)Math.Round(16*scale);
                if(cx+radius>=image.Width) continue;
                badges.Add(new Rectangle(cx-radius,cy-radius,2*radius,2*radius));
                costs.Add(cost);
                progress.Add(Progress(image,cx,cy,scale));
            }
            if(badges.Count==0 || (page==null && !progress.Any(n=>n>0))) return result;
            // Windows OCR часто пропускает отдельные цифры. Группируем
            // номера в колонку с подписью и проверяем соседние номера.
            using(var sheet=new Bitmap(150,48*badges.Count))
            using(var font=new Font("Arial",19,FontStyle.Bold,GraphicsUnit.Pixel)) {
                using(var g=Graphics.FromImage(sheet)) {
                    g.Clear(Color.White);
                    for(int i=0;i<badges.Count;i++) {
                        g.DrawString("Задание",font,Brushes.Black,5,11+i*48);
                        g.DrawImage(image,new Rectangle(94,8+i*48,32,32),badges[i],GraphicsUnit.Pixel);
                    }
                }
                for(int i=0;i<badges.Count;i++)
                    for(int j=0;j<32;j++)
                        for(int k=0;k<32;k++) {
                            int row=i*48+8+j;
                            Color c=sheet.GetPixel(94+k,row);
                            sheet.SetPixel(94+k,row,c.G<95 ? Color.Black : Color.White);
                        }
                var ids=new Dictionary<int,int>();
                foreach(var line in reader.ReadRows(sheet,true)) {
                    var match=Regex.Match(line.Text.Trim(),@"\b([0-9ЗбОO]{1,2})$",RegexOptions.IgnoreCase);
                    if(match.Success) ids[(int)((line.Y+line.H/2)/48)]=PassCard.Number(match.Groups[1].Value);
                }
                for(int i=0;i<badges.Count;i++) {
                    if(page==null && progress[i]==0) continue;
                    // Принимаем номер по двум совпадающим чтениям в соседних
                    // строках с проверенным интервалом, включая края списка.
                    var votes=ids.Where(p=>p.Key>=0 && p.Key<badges.Count && Math.Abs(p.Key-i)<=3 &&
                        Math.Abs(badges[p.Key].Y-badges[i].Y-(p.Key-i)*76*scale)<5*scale)
                        .GroupBy(p=>p.Value+i-p.Key).OrderByDescending(group=>group.Count()).ToArray();
                    if(votes.Length==0 || votes[0].Count()<2 ||
                       votes.Length>1 && votes[1].Count()==votes[0].Count()) continue;
                    int n=votes[0].Key;
                    if(n<1 || n>42) continue;
                    if(page!=null) {
                        if(n<1 || n>page.Total || costs[i]!=page.Cost(n)) continue;
                        page.Rows[n]=progress[i];
                        page.Links[n]=new Point(badges[i].Right+(int)(90*scale),badges[i].Top+badges[i].Height/2);
                        var center=badges[badges.Count/2];
                        page.Scroll=new Point(center.Right+(int)(90*scale),center.Top+center.Height/2);
                    }
                    if(progress[i]>0) result.Add(n+"|"+costs[i]+"|"+progress[i]);
                }
            }
            return result;
        }
    }
}
