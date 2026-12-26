using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Globalization;
using System.Windows.Forms;
using FishPointCheck;

namespace FishPointCatch
{
    internal sealed class CatchSignal
    {
        public readonly Rod Rod;
        public readonly string Water, Source;
        public CatchSignal(Rod rod, WaterTracker water) {
            Rod=rod;
            Water=water.Slug;
            Source=water.Source;
        }
    }

    internal sealed class LogTail
    {
        public readonly string FileName;
        long cursor = -1;
        byte[] anchor = new byte[0];
        string partial = "";
        readonly RodTracker rods;
        readonly WaterTracker water;
        readonly WaterLog waterLog=new WaterLog();
        readonly NetTrace trace = new NetTrace();
        public bool Ready { get { return cursor >= 0; } }
        public int Scene { get; private set; }
        public int Snapshot { get; private set; }
        public int Earlier { get; private set; }
        public int EarlierPoles { get; private set; }
        // A signal has no clock of its own. Only use timestamps on both
        // sides of it, within the same uninterrupted load in the snapshot.
        public readonly List<string> Visits=new List<string>();
        DateTime? previousTime;
        int previousCount;
        void ObserveTime(string line) {
            DateTimeOffset stamp;
            if(line.Length<29 || line[4]!='.' || !DateTimeOffset.TryParseExact(
                line.Substring(0,29),"yyyy.MM.dd HH:mm:ss.fffzzz",CultureInfo.InvariantCulture,
                DateTimeStyles.None,out stamp)) return;
            var now=stamp.LocalDateTime;
            if(previousTime.HasValue && now>previousTime.Value && Earlier>previousCount &&
               water.Auto && water.Slug!="" && Visits.Count<4096) {
                Visits.Add(string.Format(CultureInfo.InvariantCulture,
                    "{0:yyyy-MM-dd HH:mm:ss.fff}|{1:yyyy-MM-dd HH:mm:ss.fff}|{2}|{3}",
                    previousTime.Value,now,Earlier-previousCount,water.Slug));
            }
            previousTime=now;
            previousCount=Earlier;
        }
        public LogTail(string file, RodTracker tracker, WaterTracker location=null) {
            FileName=file;
            rods=tracker;
            water=location??new WaterTracker();
        }

        public static string Auto()
        {
            string low=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),"AppData","LocalLow");
            var roots=new[] { Path.Combine(low,"Russian Fishing LLC","Russian Fishing 4"),
                Path.Combine(low,"FishSoft LLC","Russian Fishing 4"),Path.Combine(low,"RussianFishingLLC","RussianFishing4Steam"),
                Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),"RussianFishingLLC","RussianFishing4Steam"),
                Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),"RussianFishingLLC","RussianFishing4") };
            return roots.SelectMany(d=>new[]{Path.Combine(d,"Player.log"),Path.Combine(d,"output_log.txt")})
                        .Where(File.Exists).OrderByDescending(File.GetLastWriteTimeUtc).FirstOrDefault();
        }

        static FileStream Open(string path)
        {
            return new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.ReadWrite|FileShare.Delete);
        }

        public static bool Valid(string path)
        {
            try {
                using(var f=Open(path)) {
                    byte[] data = new byte[Math.Min(f.Length,65536)];
                    var start = Encoding.UTF8.GetString(data,0,f.Read(data,0,data.Length));
                    return start.Contains("Product name: RussianFishing4") || start.Contains("RF4.Client.");
                }
            } catch (IOException) { return false; }
              catch (UnauthorizedAccessException) { return false; }
        }

        static byte[] Read(FileStream f,long pos,int count)
        {
            byte[] data=new byte[count];
            f.Position=pos;
            int n=0;
            while(n<count) {
                int read=f.Read(data,n,count-n);
                if(read==0) throw new EndOfStreamException();
                n+=read;
            }
            return data;
        }

        void Consume(byte[] bytes, List<CatchSignal> hits)
        {
            // Both the item codes and the trace are ASCII. Keep unfinished lines across reads.
            string[] lines=(partial+Encoding.ASCII.GetString(bytes)).Split('\n');
            partial=lines[lines.Length-1];
            for(int i=0;i<lines.Length-1;i++) {
                string line=lines[i].TrimEnd('\r');
                // Старый сигнал подтверждает только событие и выбранную снасть.
                // Его нельзя отправлять в очередь чтения новой карточки.
                if(waterLog.Feed(line)) {
                    previousTime=null;
                    water.Reset(waterLog.Current);
                    Scene++;
                }
                if(hits==null) ObserveTime(line);
                rods.Feed(line);
                if(trace.Feed(line) && trace.Candidate) {
                    if(hits!=null) hits.Add(new CatchSignal(rods.Current,water));
                    else {
                        Earlier++;
                        if(rods.Current.Code.StartsWith("tele_",StringComparison.OrdinalIgnoreCase)) EarlierPoles++;
                    }
                }
            }
            if(partial.Length>8192) { trace.Reset(); partial=""; }
        }

        public List<CatchSignal> Poll()
        {
            var hits=new List<CatchSignal>();
            using(var f=Open(FileName)) {
                long end=f.Length;
                // Restore selections up to the snapshot boundary without replaying old catches.
                if (cursor<0 || end<cursor || end-cursor>4194304 ||
                    !anchor.SequenceEqual(Read(f,cursor-anchor.Length,anchor.Length))) {
                    Scene++;
                    waterLog.Clear();
                    water.Reset();
                    cursor=-1;
                    partial="";
                    trace.Reset();
                    rods.ClearSelection();
                    Earlier=EarlierPoles=0;
                    Visits.Clear();
                    previousTime=null;
                    for(long pos=0;pos<end;pos+=65536)
                        Consume(Read(f,pos,(int)Math.Min(end-pos,65536)),null);
                    Snapshot++;
                    // A trace that began before attachment must not trigger OCR.
                    if("UsePodsak 00\r".StartsWith(partial,StringComparison.Ordinal)) partial="";
                } else {
                    if(end==cursor) return hits;
                    Consume(Read(f,cursor,(int)(end-cursor)),hits);
                }
                int len=(int)Math.Min(96,end);
                anchor=Read(f,end-len,len);
                cursor=end;
                return hits;
            }
        }
    }

    internal static class ScreenGrab
    {
        [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left,Top,Right,Bottom; }
        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [StructLayout(LayoutKind.Sequential)] struct CursorInfo {
            public int Size,Flags;
            public IntPtr Handle;
            public Point Position;
        }
        [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CursorInfo data);
        static IntPtr lastGame;
        internal static IntPtr ActiveGame {
            get { return lastGame!=IntPtr.Zero && GetForegroundWindow()==lastGame ? lastGame : IntPtr.Zero; }
        }
        [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
        [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
        [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
        [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
        [DllImport("user32.dll")] static extern void mouse_event(uint flags,uint x,uint y,int data,UIntPtr info);

        internal static bool ScanInterrupted(IntPtr game) {
            return game!=IntPtr.Zero && (GetForegroundWindow()!=game ||
                (GetAsyncKeyState(0x1B)&0x8000)!=0 || Control.MouseButtons!=MouseButtons.None);
        }

        // Только для явно запрошенного обхода. Не активируем окно игры
        // и не продолжаем ввод после ухода курсора или смены фокуса.
        internal static string PassInput(IntPtr game,Point target,int wheel,bool position) {
            if(game==IntPtr.Zero || game!=ActiveGame || !IsGame(game)) return "РР4 потеряла фокус";
            if(ScanInterrupted(game)) return "Ввод прерван";
            Point screen=target;
            if(!ClientToScreen(game,ref screen)) return "Не удалось определить положение окна";
            if(WindowFromPoint(screen)!=game) return "Элемент игры перекрыт";
            if(position) return SetCursorPos(screen.X,screen.Y) ? null : "Не удалось навести курсор";
            // Смена значка курсора в Unity не означает его перемещение.
            // Проверяем фактическую позицию независимо от видимости значка.
            Point current;
            if(!GetCursorPos(out current)) return "Не удалось проверить курсор";
            if(current!=screen) return "Курсор сдвинулся с элемента";
            if(ScanInterrupted(game)) return "Ввод прерван";
            if(wheel!=0) mouse_event(0x0800,0,0,120*wheel,UIntPtr.Zero);
            else {
                mouse_event(0x0002,0,0,0,UIntPtr.Zero);
                try { System.Threading.Thread.Sleep(60); }
                finally { mouse_event(0x0004,0,0,0,UIntPtr.Zero); }
            }
            return null;
        }
        // Only sample a visible pointer over the active, already verified RF4 client.
        public static bool Pointer(out Point p)
        {
            p=Point.Empty;
            var h=lastGame;
            if(h==IntPtr.Zero || GetForegroundWindow()!=h) return false;
            var info=new CursorInfo { Size=Marshal.SizeOf(typeof(CursorInfo)) };
            Bounds bounds;
            var origin=Point.Empty;
            if(!GetCursorInfo(ref info) || (info.Flags&1)==0 || !GetClientRect(h,out bounds) ||
               !ClientToScreen(h,ref origin)) return false;
            p=new Point(info.Position.X-origin.X,info.Position.Y-origin.Y);
            return p.X>=0 && p.Y>=0 && p.X<bounds.Right && p.Y<bounds.Bottom;
        }
        [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Bounds r);
        [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Point p);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out int id);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder title,int size);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder title,int size);

        static bool IsGame(IntPtr window)
        {
            int id;
            GetWindowThreadProcessId(window,out id);
            if(id==0) return false;
            using(var p=Process.GetProcessById(id)) {
                switch(p.ProcessName.ToLowerInvariant()) {
                    case "rf4_x64": case "rf4_x86": case "rf4": case "russianfishing4": case "russianfishing4steam": return true;
                }
            }
            var title = new StringBuilder(160);
            var kind = new StringBuilder(80);
            GetWindowText(window,title,160);
            GetClassName(window,kind,80);
            string s=title.ToString().ToLowerInvariant();
            return kind.ToString()=="UnityWndClass" && (s.StartsWith("russian fishing 4") || s.StartsWith("русская рыбалка 4") || s.StartsWith("russianfishing4"));
        }

        public static Rectangle Area(RectangleF relative,Size size)
        {
            if (relative.IsEmpty) return new Rectangle(Point.Empty,size);
            return Rectangle.Intersect(new Rectangle(Point.Empty,size),Rectangle.Round(new RectangleF(
                relative.X*size.Width,relative.Y*size.Height,relative.Width*size.Width,relative.Height*size.Height)));
        }

        public static Bitmap Game(RectangleF relative)
        {
            lastGame=IntPtr.Zero;
            IntPtr h=GetForegroundWindow();
            Bounds r;
            var pt=Point.Empty;
            if(h==IntPtr.Zero || !IsGame(h) || !GetClientRect(h,out r) || !ClientToScreen(h,ref pt)) return null;
            var box=Area(relative,new Size(r.Right-r.Left,r.Bottom-r.Top));
            if(box.Width<12 || box.Height<8) return null;
            box.Offset(pt);
            var bmp=new Bitmap(box.Width,box.Height,PixelFormat.Format32bppArgb);
            try {
                using (var g=Graphics.FromImage(bmp)) g.CopyFromScreen(box.Location,Point.Empty,box.Size,CopyPixelOperation.SourceCopy);
                if(GetForegroundWindow()==h) { lastGame=h; return bmp; }
                bmp.Dispose();
                return null;
            } catch { bmp.Dispose(); throw; }
        }
    }

    internal sealed class Votes
    {
        readonly Dictionary<string,List<Result>> groups=new Dictionary<string,List<Result>>();
        public Result Winner {
            get {
                var options=groups.Values.OrderByDescending(g=>g.Count).ToList();
                if(options.Count==0 || (options.Count>1 && options[0].Count==options[1].Count)) return null;
                return options[0].OrderBy(x=>x.Approximate).First();
            }
        }
        public bool Repeated { get { var r=Winner; return r!=null && groups[r.Key].Count>=2; } }
        public int Count { get { var r=Winner; return r==null ? 0 : groups[r.Key].Count; } }
        public string Confirmed(Func<Result,string> field) {
            var r=Winner;
            if(r==null) return "";
            var data=groups[r.Key].Select(field).Where(v=>v!="").ToArray();
            return data.Length>=2 && data.All(x=>x==data[0]) ? data[0] : "";
        }
        public string Status {
            get {
                if(groups.Count==0) return "Не распознано";
                return Repeated && groups.Count==1 && !Winner.Approximate ? "Распознано" : "Проверить";
            }
        }
        public void Add(Result r) {
            if(r==null) return;
            if(!groups.ContainsKey(r.Key)) groups[r.Key]=new List<Result>();
            groups[r.Key].Add(r);
        }
    }

    internal sealed class Journal : IDisposable
    {
        public readonly string PathName;
        readonly StreamWriter file;
        DateTime previous;
        public Journal(string folder)
        {
            Directory.CreateDirectory(folder);
            string stem="FishPoint-Catch_"+DateTime.Now.ToString("yyyy-MM-dd_HH-mm-ss");
            for(int i=0;;i++) {
                PathName=Path.Combine(folder,stem+(i==0?"":"_"+i)+".csv");
                try {
                    file=new StreamWriter(new FileStream(PathName,FileMode.CreateNew,FileAccess.Write,FileShare.Read),new UTF8Encoding(true));
                    break;
                } catch(IOException) { if(i>=100 || !File.Exists(PathName)) throw; }
            }
            file.AutoFlush=true;
            file.WriteLine("Номер;Местное время сигнала;Улов;Вес (г);Статус;Удилище по логу;Код удилища;"+
                "Наживка или приманка;Источник наживки;Длина (см);Дип;Оснастка;Катушка;Леска;Поводок;Лидкор;Крючок;Модель с экрана;"+
                "Источник снасти;Снасть обновлена;Возраст данных (с);Совпадений OCR;Интервал сигналов (с);"+
                "Наживка обновлена;Возраст наживки (с);Водоём;Источник водоёма;Код водоёма");
        }
        static string Escape(string value)
        {
            value=value.Trim();
            if(value.Length>0 && "=+-@".IndexOf(value[0])>=0) value="'"+value;
            return value.IndexOfAny(new[]{';','"','\r','\n'})<0 ? value : "\""+value.Replace("\"","\"\"")+"\"";
        }
        public string Save(int n, DateTime moment, Votes votes, string status, Rod rod, Gear snapshot,
                           string water="", string waterSource="")
        {
            var r=votes.Winner;
            var g=snapshot??new Gear();
            bool setup=g.Seen!=default(DateTime);
            string source=!setup ? "" : g.Manual ? "Вручную" : "Окно снасти (OCR)";
            string card=votes.Confirmed(x=>x.Bait);
            bool useCard=!g.Manual && card!="";
            string bait=useCard ? card : g.Bait;
            string origin=useCard ? "Карточка улова (OCR)" : g.BaitSource!="" ? g.BaitSource :
                bait=="" ? "Не определено" : source;
            DateTime updated=useCard ? moment : g.Updated;
            var row=new[]{n.ToString(),moment.ToString("yyyy-MM-dd HH:mm:ss.fff",CultureInfo.InvariantCulture),
                r==null?"":r.Name,r==null?"":r.Grams.ToString(),status,rod.Caption,rod.Code,bait,origin,
                votes.Confirmed(x=>x.LengthCm),g.Dip,g.Rig,g.Reel,g.Line,g.Leader,g.Leadcore,g.Hook,g.Model,source,
                !setup?"":g.Seen.ToString("yyyy-MM-dd HH:mm:ss",CultureInfo.InvariantCulture),
                !setup?"":Math.Max(0,(long)(moment-g.Seen).TotalSeconds).ToString(),votes.Count.ToString(),
                previous==default(DateTime)?"":Math.Max(0,(long)(moment-previous).TotalSeconds).ToString(),
                bait==""?"":updated.ToString("yyyy-MM-dd HH:mm:ss",CultureInfo.InvariantCulture),
                bait==""?"":Math.Max(0,(long)(moment-updated).TotalSeconds).ToString(),
                WaterTracker.Name(water),waterSource,water};
            file.WriteLine(string.Join(";",row.Select(Escape)));
            previous=moment;
            return bait;
        }
        public void Dispose() { file.Dispose(); }
    }
}
