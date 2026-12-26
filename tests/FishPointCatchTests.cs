using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Reflection;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Windows.Forms;
using FishPointCatch;

class CatchTests
{
    static void Check(bool success,string msg) {
        if(!success) throw new Exception(msg);
    }
    static string Block() {
        string b="UsePodsak 00\r\nUnityEngine.DebugLogHandler:Log\r\nUnityEngine.Logger:Log\r\nUnityEngine.Debug:Log\r\nRF4.Client.FishingScene.Test:Check()\r\n" +
            "RF4.Client.FishingScene.Fisher:Test()\r\nTest:Step()\r\nRF4.Client.Test:";
        return b.PadRight(656,'x') + "\r\n\r\n";
    }
    static Bitmap Synthetic(string fish,string weight)
    {
        var bmp=new Bitmap(920,420);
        using (var g=Graphics.FromImage(bmp))
        using (var name=new Font("Segoe UI",25,FontStyle.Bold))
        using (var mass=new Font("Segoe UI",16,FontStyle.Bold)) {
            g.Clear(Color.FromArgb(30,40,44));
            g.DrawString(fish,name,Brushes.White,265,80);
            g.DrawString(weight,mass,Brushes.White,268,138);
        }
        return bmp;
    }
    static object Field(CatchForm f,string key) {
        return typeof(CatchForm).GetField(key,BindingFlags.NonPublic|BindingFlags.Instance).GetValue(f);
    }

    static List<Row> Lines(params string[] labels) {
        return labels.Select((s,i)=>new Row(s,20,20+i*36,220,26)).ToList();
    }

    static Bitmap EquipmentCard() {
        var image=new Bitmap(950,520);
        using(var g=Graphics.FromImage(image))
        using(var font=new Font("Segoe UI",18,FontStyle.Bold)) {
            g.Clear(Color.FromArgb(30,40,44));
            int y=24;
            foreach(var text in new[]{"Kama Fantazia FD370","Оснастка","Простая донная","Разобрать",
                "Zenith Etalon Mugga S1","Nature Червь навозный","Тип: Черви","Кол-во: 1 шт","Леска: Super Line - 3lb"}) {
                g.DrawString(text,font,Brushes.White,60,y);
                y+=54;
            }
        }
        return image;
    }

    static void CheckGear(string tmp,Reader reader) {
        var feeder=new Rod("Фидер FD370 №1","feeder_10126_FD370");
        var other=new Rod("Фидер FD370 №2","feeder_10126_FD370");
        var spin=new Rod("Спиннинг S60L №1","spin_10003_S60L");
        var now=DateTime.Now;
        var rows=Lines("Kama Fantazia FD370","Оснастка","Простая донная","Изменить...",
            "Nature Мотыль О","Тип: Личинка","Nature Опарыш О","Тип: Личинка","Mad Mayers Клубника О",
            "Zenith Etalon Mugga S1","Express Fishing Lacerti NG 4000","Solid Materials HiPower Braid 30LB MC 300m",
            "Флюорокарбон 7,4 кг О");
        var kit=GearReader.Read(rows,feeder,now);
        Check(kit!=null && kit.Bait=="Мотыль + Опарыш" && kit.Dip=="Клубника" &&
            kit.Rig=="Простая донная" && kit.Hook!="" && kit.Reel!="" && kit.Line!="" && kit.Leader!="","Bait, dip and equipment");
        Check(GearReader.Read(rows,spin,now)==null && GearReader.Read(rows,Rod.Unknown,now)==null,"Model mismatch");
        Check(GearReader.Read(Lines("Опарыш","Червь","Каша овсяная"),feeder,now)==null,"No bait from inventory");
        var lure=GearReader.Read(Lines("Express Fishing Corona S60L","Оснастка","Разобрать",
            "Искусственная приманка","YIin-Uistin 0rig Popper 4-F006 О","Тип: Топвотер"),spin,now);
        Check(lure!=null && lure.Bait=="Orig Popper 4-F006","Spinning lure");
        var color=GearReader.Read(Lines("Sputnik Alfa Caster CF70UL Red","Оснастка","Разобрать",
            "Искусственная приманка","YIin-Uistin 0rig Popper 4-F006 О"),new Rod("test","cast_001_CF70UL"),now);
        Check(color!=null && color.Bait==lure.Bait,"Color suffix");
        var memory=new GearMemory();
        Check(!memory.Observe(feeder,kit) && memory.Get(feeder)==null,"Require two frames");
        Check(memory.Observe(feeder,kit) && memory.Get(other)==null,"Separate identical rods");
        memory.Observe(spin,lure); memory.Observe(spin,lure);
        Check(memory.Get(feeder).Bait==kit.Bait && memory.Get(spin).Bait==lure.Bait,"Switch back");
        var changed=new Gear {Seen=now,Bait="Муха"};
        memory.Observe(feeder,changed);
        Check(memory.Get(feeder).Bait=="" && memory.Get(feeder).Line==kit.Line,"Forget old bait, retain confirmed line");
        memory.Observe(feeder,new Gear {Seen=now,Bait="Муха",Hook="S1"});
        Check(memory.Get(feeder).Bait=="Муха" && memory.Get(feeder).Hook=="","Unstable secondary field");
        var manual=new Gear {Manual=true,Seen=now,Bait="=Тест; \"ручной\""};
        memory.Set(feeder,manual); memory.Observe(feeder,kit); memory.Observe(feeder,kit);
        Check(memory.Get(feeder)==manual,"Manual override");
        memory.ClearAutomatic();
        Check(memory.Get(feeder)==manual && memory.Get(spin)==null,"Clear automatic only");
        memory.Clear();
        Check(memory.Get(feeder)==null,"No stale choice after reset");
        var card=Reader.Parse(Lines("Окунь","489 г","Длина: 28,5 см","Наживка: Мотыль"));
        Check(card!=null && card.Bait=="Мотыль" && card.LengthCm=="28,5","Catch details");
        var votes=new Votes();
        votes.Add(card);
        Check(votes.Confirmed(x=>x.Bait)=="","One reading insufficient");
        votes.Add(card);
        string csvPath;
        using(var journal=new Journal(tmp)) {
            csvPath=journal.PathName;
            journal.Save(1,now,votes,votes.Status,feeder,kit,"vyunok","Экран РР4 (OCR)");
            journal.Save(2,now.AddSeconds(12),votes,votes.Status,other,manual);
            journal.Save(3,now.AddSeconds(15),new Votes(),"Не распознано",Rod.Unknown,null);
        }
        {
            var csv=File.ReadAllLines(csvPath);
            Check(csv[0].Split(';').Length==28 && csv[1].Contains(";Мотыль;Карточка улова (OCR);28,5;Клубника;") &&
                csv[1].EndsWith(";Вьюнок;Экран РР4 (OCR);vyunok"),"CSV details");
            Check(csv[2].Contains("\"'=Тест; \"\"ручной\"\"\";Вручную") && csv[2].Contains(";12;2;12;") && csv[2].EndsWith(";12;;;"),"CSV escapes");
            Check(csv[3].Contains(";;Не определено;;") && csv[3].Split(';').Length==28,"CSV unknown");
        }
        using(var image=EquipmentCard()) {
            var words=reader.ReadRows(image);
            Console.WriteLine("Rig OCR: "+string.Join(" | ",words.Select(r=>r.Text)));
            var found=GearReader.ReadSetup(words,feeder,now,image,reader);
            Check(found!=null && found.Bait=="Червь навозный" && found.Line=="Express Fishing Super Line - 3lb","OCR of a setup screen");
            var buffer=typeof(Reader).GetField("spare",BindingFlags.NonPublic|BindingFlags.Instance);
            var bytes=(byte[])buffer.GetValue(reader);
            Check(bytes!=null && bytes.All(b=>b==0),"Frame pixels were cleared");
            reader.ReadRows(image);
            Check(object.ReferenceEquals(bytes,buffer.GetValue(reader)),"Reuse the cleared buffer");
            reader.ReleaseBuffer();
            Check(buffer.GetValue(reader)==null,"Release the idle buffer");
        }
        CheckLine();
    }

    static void CheckLine() {
        var a=new Rod("Телескопическое удилище tl16 №1","tele_10012_tl16");
        var b=new Rod("Телескопическое удилище tl16 №2","tele_10012_tl16");
        var now=DateTime.Now;
        Func<string[],Gear> read=parts=>GearReader.Read(Lines(new[]{"Express Fishing TeleStick TL16","Оснастка","Разобрать"}.Concat(parts).ToArray()),a,now);
        var thin=read(new[]{"Леска","Express Fishing","Super Line - 3lb","Поводок: 11 кг","Nature Муха"});
        var thick=read(new[]{"Леска: Mono Original - 25LB Gray","Nature Муха"});
        Check(thin.Line=="Express Fishing Super Line - 3lb","Separate brand and line");
        Check(thick.Line.Contains("25LB"),"Line without brand");
        Check(read(new[]{"Simmons Mono Original - 2,5 LB Gray"}).Line.Contains("2.5LB"),"Decimal point preserved");
        Check(read(new[]{"Леска","Нейлон 0,14 мм 1,5 кг"}).Line=="1,5 кг","Labeled breaking strain");
        Check(read(new[]{"Флюорокарбон 1,5 кг","Поводок: 4 кг","Сила фрикциона: 9 кг"}).Line=="","Not leader or reel");
        Check(read(new[]{"Поводок: Super Line - 3lb"}).Line=="","Leader name excluded");
        Check(read(new[]{"Поводок","Super Line - 3lb"}).Line=="","Separate leader label excluded");
        var full=read(new[]{"Оснастка: Простая донная","Катушка: Express Fishing","Lacerti NG 4000",
            "Крючок: Zenith Etalon Mugga S1","Лидкор: Simmons Leadcore Elastic Brown Camo 25LB",
            "Поводок: Simmons Carbon Leader 12","Леска: Super Line - 3lb","Дип: Клубника","Наживка: Мотыль"});
        Check(full.Fields.All(s=>s!=""),"Labeled setup, including split reel: "+string.Join("|",full.Fields));
        Check(read(new[]{"Super Line - 3lb","Super Line - 5lb"}).Line=="Неоднозначно","Ambiguous line");
        var m=new GearMemory();
        m.Observe(a,thin); m.Observe(a,thin);
        m.Observe(b,thick); m.Observe(b,thick);
        var original=m.Get(a);
        Check(original.Line==thin.Line && m.Get(b).Line==thick.Line,"Separate lines on identical rods");
        m.Quick(a,"Червь","test",now.AddMinutes(10));
        Check(m.Get(a).Line==thin.Line && m.Get(a).LineTime==now,"Quick bait does not refresh line age");
        m.Observe(a,thick);
        Check(m.Get(a).Line!=thin.Line && m.Get(a).Line!=thick.Line,"Do not trust first replacement");
        m.Observe(a,thick);
        Check(m.Get(a).Line==thick.Line && original.Line==thin.Line,"Confirmed replacement and immutable old catch");
        m.Quick(a,"Червь","test",now.AddHours(23));
        m.Expire(now.AddHours(24));
        Check(m.Get(b)==null && m.Get(a).Line=="" && m.Get(a).Bait=="Червь","24 hour cleanup");
        m.Expire(now.AddHours(48));
        Check(m.Get(a)==null,"Quick-menu cache also expires");
    }

    static void CheckQuickBait(Reader reader,string tmp)
    {
        var t=DateTime.Now;
        var rod=new Rod("Фидер FD370 №1","feeder_10126_FD370");
        var second=new Rod("Фидер FD370 №2","feeder_10126_FD370");
        var mem=new GearMemory();
        var state=new QuickBait();
        var rig=new Gear {Bait="Червь",Dip="Клубника",Reel="Test",Seen=t.AddSeconds(-120)};
        mem.Set(rod,rig);
        var blank=new List<Row>();
        var rows=Lines("Выбор наживки","Червь","Мотыль","Кузнечик");
        var frame=new BaitFrame(rows,t);
        Check(frame.Menu && frame.Hit(new Point(42,95))=="Мотыль" && frame.Hit(new Point(750,95))==null,"Menu hit");
        state.Feed(frame,rod,mem);
        state.Feed(new BaitFrame(blank,t.AddMilliseconds(200)),rod,mem);
        Check(mem.Get(rod)==rig,"Opening and canceling menu does not change bait");
        state.Click(new Point(42,95),t.AddMilliseconds(100));
        state.Feed(frame,rod,mem);
        Check(!state.Feed(new BaitFrame(blank,t.AddMilliseconds(200)),rod,mem),"Wait for menu closure");
        Check(state.Feed(new BaitFrame(blank,t.AddMilliseconds(480)),rod,mem),"Quick menu selected");
        var chosen=mem.Get(rod);
        Check(chosen.Bait=="Мотыль" && chosen.Reel==rig.Reel && chosen.Dip=="" &&
            chosen.Seen==rig.Seen && chosen.BaitSource==QuickBait.MenuSource && rig.Bait=="Червь" && mem.Get(second)==null,
            "Bait update preserves equipment, old snapshot and separate rods");
        var notice=Lines("Приманка: Orig Popper 4-F006");
        Check(!state.Feed(new BaitFrame(notice,t.AddSeconds(1)),second,mem),"One caption insufficient");
        Check(state.Feed(new BaitFrame(notice,t.AddSeconds(1.3)),second,mem) &&
            mem.Get(second).Bait=="Orig Popper 4-F006","No rig previously seen");
        Check(!state.Feed(new BaitFrame(Lines("Магазин","Наживка: Опарыш"),t.AddSeconds(2)),rod,mem),"Ignore shop");
        Check(new BaitFrame(Lines("Наживка: Опарыш","Наживка: Червь"),t).Notice==null,"Ignore competing names");
        Check(new BaitFrame(Lines("Наживка изменена на Мотыль"),t).Notice=="Мотыль","Change message");
        state.Feed(new BaitFrame(rows,t.AddSeconds(3)),rod,mem);
        state.Click(new Point(42,60),t.AddSeconds(3.1));
        state.Feed(new BaitFrame(rows,t.AddSeconds(3.8)),rod,mem);
        state.Feed(new BaitFrame(blank,t.AddSeconds(4)),rod,mem);
        state.Feed(new BaitFrame(blank,t.AddSeconds(4.3)),rod,mem);
        Check(mem.Get(rod)==chosen,"Click with no immediate closure ignored");
        string path;
        using(var file=new Journal(tmp)) {
            path=file.PathName;
            var votes=new Votes();
            votes.Add(new Result{Name="Язь",Grams=246});
            votes.Add(new Result{Name="Язь",Grams=246});
            file.Save(1,t.AddSeconds(5.1),votes,votes.Status,rod,chosen);
            file.Save(2,t.AddSeconds(6.3),votes,votes.Status,second,mem.Get(second));
        }
        var csv=File.ReadAllLines(path);
        Check(csv[1].Contains(";Мотыль;Быстрое меню (по щелчку);") && csv[1].EndsWith(";5;;;") &&
            csv[1].Contains(";125;2;") && csv[2].Split(';')[18]=="" && csv[2].Contains(";Orig Popper 4-F006;Подпись в игре (OCR);"),
            "Independent bait source and age");
        using(var screen=new Bitmap(920,500))
        using(var g=Graphics.FromImage(screen))
        using(var font=new Font("Segoe UI",22,FontStyle.Bold)) {
            g.Clear(Color.FromArgb(30,40,44));
            g.DrawString("Выбор наживки",font,Brushes.White,60,35);
            g.DrawString("Червь",font,Brushes.White,60,220);
            g.DrawString("Мотыль",font,Brushes.White,345,220);
            g.DrawString("Опарыш",font,Brushes.White,630,220);
            var recognized=reader.ReadRows(screen);
            Console.WriteLine("Menu OCR: "+string.Join(" | ",recognized.Select(r=>r.Text)));
            Check(new BaitFrame(recognized,t).Hit(new Point(409,155))=="Мотыль","OCR tile coordinates");
            g.Clear(Color.FromArgb(30,40,44));
            g.DrawString("Наживка: Опарыш",font,Brushes.White,60,220);
            var toast=new BaitFrame(reader.ReadRows(screen),t.AddSeconds(6));
            Check(toast.Notice=="Опарыш" && toast.VerifyNotice(screen,reader),"Short notification re-read");
            Check(state.Feed(toast,rod,mem,true) && mem.Get(rod).Bait=="Опарыш","Short notification stored");
        }
    }

    static void CheckWater(Reader reader,string tmp) {
        var tracker=new WaterTracker();
        tracker.Reset();
        var t=DateTime.UtcNow;
        Check(tracker.Slug=="" && tracker.Auto,"Unknown at startup");
        foreach(string slug in "strafnoi_prud vyunok komarinoe losinoe belaya old_burg kuori bear volkhov donets sura ladoga amber archipelago ahtuba copper tunguska yama norway".Split(' ')) {
            string name=WaterTracker.Name(slug);
            Check(WaterTracker.Detect(Lines("Загрузка...",name),1920,1080,true)==slug,"Catalogue "+slug);
        }
        Check(WaterTracker.Detect(Lines("Чат","Река Вьюнок"),1920,1080,true)=="","Chat");
        Check(WaterTracker.Detect(Lines("оз. Куори","р. Яма"),1920,1080,true)=="","Ambiguous");
        Check(WaterTracker.Detect(Lines("Переехать","Ладожское озеро"),1920,1080,false)=="","Preview");
        Check(WaterTracker.Detect(Lines("Михаил: р. Вьюнок","Куори 54:22","Яма"),1920,1080,false)=="","Free text");
        Check(WaterTracker.Detect(Lines("Текущий водоём: оз. Медвежье"),1920,1080,false)=="bear","Current");
        Check(WaterTracker.Detect(Lines("р. Северский Донец"),1920,1080,false)=="donets","Header");
        foreach(string slug in new[]{"vyunok","old_burg","tunguska"}) {
            using(var bmp=Synthetic(WaterTracker.Name(slug),"Загрузка...")) {
                var rows=reader.ReadRows(bmp);
                var choice=WaterTracker.Detect(rows,bmp.Width,bmp.Height,true);
                Console.WriteLine("Water OCR: "+string.Join(" | ",rows.Select(x=>x.Text))+" => "+choice);
                Check(choice==slug,"Water title OCR "+slug);
                Check(!tracker.Observe(choice,t),"One frame");
                Check(tracker.Observe(choice,t.AddSeconds(1)) && tracker.Slug==slug,"Confirmed");
            }
        }
        tracker.Reset();
        Check(tracker.Slug=="","No stale location after travel");
        tracker.Choose("belaya");
        tracker.Reset();
        Check(!tracker.Observe("kuori",t) && !tracker.Observe("kuori",t.AddSeconds(1)) && tracker.Slug=="belaya","Manual");
        tracker.Choose(null);
        Check(tracker.Auto && tracker.Slug=="","Return to automatic");
        string path=Path.Combine(tmp,"travel.log");
        string marker="Unloading 5 Unused Serialized files (Serialized files now loaded: 0)\r\n";
        File.WriteAllText(path,marker);
        var tail=new LogTail(path,new RodTracker());
        tail.Poll();
        int start=tail.Scene;
        File.AppendAllText(path,marker.Substring(0,20));
        tail.Poll();
        Check(tail.Scene==start,"Split travel marker");
        File.AppendAllText(path,marker.Substring(20));
        tail.Poll();
        Check(tail.Scene==start+1,"One travel");
    }

    static PassScan.Page ListPage(int branch,int first,int last) {
        var page=new PassScan.Page { Branch=branch, Scroll=new Point(1200,650),Back=new Point(64,196),
            Message=branch==1?"season\textra\t1\t90\t0\t11":"season\tbase\t1\t55\t0\t7", Score=1 };
        for(int i=first;i<=last;i++) page.Rows.Add(i,i==6?180:0);
        return page;
    }

    static void CheckCardScroll() {
        string command="scan-pass\tbase,"+string.Join(",",Enumerable.Range(1,29).Select(i=>i==12?"12":"1"))+
            "\textra,"+string.Join(",",Enumerable.Range(1,42).Select(i=>i==32?"14":i==27?"g1000":"1"));
        var scan=new PassScan(command);
        var list=ListPage(2,1,12);
        list.Rows[12]=105;
        list.Links[12]=new Point(1249,850);
        var card=new PassScan.Page {Branch=2,Card=12,Close=new Point(1559,157),Scroll=new Point(960,731),
            Thumb=113,Message="pass\tbase\t12\tsteps\t7\t12"};
        Func<int,int,string[]> rows=(n,k)=>Enumerable.Range(n,k).Select(i=>"Fish"+i+"|45||||").ToArray();
        card.Fish=rows(1,6);
        Check(scan.Advance(list).Target==list.Links[12],"Open 7/12");
        var move=scan.Advance(card);
        Check(move.Target==card.Scroll && move.Wheel<0 && scan.Confirmed.Split('\t').Length==12,"Scroll inside 7/12");
        card.Message=null;
        card.Thumb=279;
        card.Fish=rows(4,4);
        Check(scan.Advance(card).Target==card.Close && scan.Confirmed.Split('\t').Length==13 &&
            scan.Confirmed.Contains("Fish7|45"),"Seventh fish below the fold");
        Check(scan.Advance(list).Wheel<0,"Continue past 7/12");
        scan=new PassScan(command);
        list.Rows[12]=180;
        list.Message="season\tbase\t1\t55\t0\t7\t6|1|180\t12|2|180";
        Check(scan.Advance(list).Target==list.Links[12],"Verify apparent completion");
        card.Message="pass\tbase\t12\tsteps\t11\t12";
        card.Fish=rows(1,11);
        Check(scan.Advance(card).Target==card.Close,"Read exact count");
        scan.Advance(list);
        scan.Advance(ListPage(2,10,29));
        scan.Advance(new PassScan.Page {Extra=new Point(1340,600)});
        scan.Advance(ListPage(1,1,42));
        Check(scan.Ended && !scan.Status.Contains("расхождение"),"Partial card overrides repeated false check");
        scan=new PassScan(command);
        list=ListPage(1,1,32);
        list.Rows[32]=180;
        list.Links[32]=new Point(1222,620);
        card.Branch=1;
        card.Card=32;
        card.Thumb=137;
        card.Message="pass\textra\t32\tdone\t1\t1";
        card.Fish=rows(1,5);
        Check(scan.Advance(list).Target==list.Links[32] && scan.Advance(card).Wheel<0,"Open completed 14/14");
        card.Thumb=300;
        card.Message=null;
        card.Fish=rows(5,5);
        Check(scan.Advance(card).Wheel<0,"Second page");
        card.Thumb=488;
        card.Bottom=true;
        card.Fish=rows(11,4);
        Check(scan.Advance(card).Wheel>0,"Backtrack after skipped fish");
        card.Thumb=420;
        card.Bottom=false;
        card.Fish=rows(8,5);
        Check(scan.Advance(card).Target==card.Close && scan.Confirmed.Split('\t').Length==20,"Completed 14/14");
        scan=new PassScan(command);
        scan.Advance(list);
        Check(scan.Advance(card).Wheel>0,"Reopen scrolled card at top");
        card.Message="pass\textra\t32\tdone\t1\t1";
        card.Thumb=137;
        Check(scan.Advance(card).Wheel<0 && scan.Advance(card).Wheel<0 && scan.Advance(card).Target==card.Close,
            "Stuck inner scrollbar must not stop the rest of the scan");
        scan=new PassScan(command);
        scan.Advance(list);
        scan.Advance(card);
        card.Card=31;
        Check(scan.Advance(card)==null && scan.Ended && scan.Confirmed==null,"Never mix two tasks");
        scan=new PassScan(command);
        list.Rows[27]=0;
        list.Links[27]=new Point(1222,320);
        card.Card=27;
        card.Message="pass\textra\t27\tgrams\t950\t1000";
        card.Fish=new[]{"Синец|300||||","Синец|350||||","Синец|300||||"};
        card.FishY.AddRange(new double[]{400,494,588});
        card.ThumbHeight=304;
        Check(scan.Advance(list).Target==list.Links[27],"Check even a tiny weight with no visible arc");
        Check(scan.Advance(card).Wheel<0 && scan.Status.Contains("рыб 3"),"Separate identical weights");
        card.Bottom=true;
        card.Thumb=231;
        card.Message=null;
        card.FishY.Clear();
        card.FishY.AddRange(new double[]{212,306,400});
        Check(scan.Advance(card).Target==card.Close && scan.Confirmed.Contains("950\t1000") &&
            scan.Confirmed.Split('\t').Length==9,"Weight from game and no repeated rows");
    }

    static void CheckPassCleanup(CatchForm form) {
        const BindingFlags flags=BindingFlags.NonPublic|BindingFlags.Instance;
        var buffer=typeof(Reader).GetField("spare",flags);
        var reader=new Reader();
        using(var frame=Synthetic("Новогодние задания","MMXXVII"))
            reader.ReadRows(frame);
        var pixels=(byte[])buffer.GetValue(reader);
        Check(pixels!=null && pixels.All(b=>b==0),"OCR zeroes the frame after reading");
        using(var sink=new StreamWriter(Stream.Null)) {
            typeof(CatchForm).GetField("channel",flags).SetValue(form,sink);
            typeof(CatchForm).GetField("gearReader",flags).SetValue(form,reader);
            typeof(CatchForm).GetField("passScan",flags).SetValue(form,new PassScan());
            typeof(CatchForm).GetField("scanKey",flags).SetValue(form,"previous card");
            typeof(CatchForm).GetMethod("EndPassScan",flags).Invoke(form,new object[]{"test"});
            Check(buffer.GetValue(reader)==null && Field(form,"passScan")==null &&
                Field(form,"scanKey")==null,"Do not retain a frame buffer or card after a scan");
            typeof(CatchForm).GetField("channel",flags).SetValue(form,null);
        }
    }

    static void CheckPassScan() {
        CheckCardScroll();
        var menu=new PassScan.Page {Base=new Point(580,600),Extra=new Point(1340,600)};
        var scan=new PassScan();
        Check(scan.Advance(menu).Target==menu.Base,"Choose base first");
        Check(scan.Advance(ListPage(2,10,17)).Wheel>0,"Scroll to first task");
        Check(scan.Advance(ListPage(2,1,9)).Wheel<0,"Start reading from first task");
        Check(scan.Confirmed.StartsWith("season\tbase"),"Import verified page");
        for(int n=8;n<22;n+=7) scan.Advance(ListPage(2,n,n+8));
        Check(scan.Advance(ListPage(2,22,29)).Target==new Point(64,196),"Back to calendars");
        Check(scan.Advance(menu).Target==menu.Extra,"Switch to extra");
        for(int n=1;n<35;n+=7) scan.Advance(ListPage(1,n,n+8));
        var last=ListPage(1,35,42);
        last.Exit=new Point(1880,40);
        var exit=scan.Advance(last);
        Check(exit.Target==last.Exit && exit.Wheel==0 && !scan.Ended && scan.Count==71 &&
              scan.Confirmed==last.Message,"Exit only after both tracks and keep the last result");
        Check(scan.Advance(new PassScan.Page {Outside=true})==null && scan.Ended &&
              scan.Status.Contains("пасс закрыт") && scan.Confirmed==null,"Confirm exit");
        Check(scan.Advance(menu)==null,"No more input after exit");
        scan=new PassScan();
        scan.Advance(ListPage(1,1,42));
        scan.Advance(menu);
        var finalBase=ListPage(2,1,29);
        finalBase.Exit=last.Exit;
        finalBase.Score=2;
        Check(scan.Advance(finalBase).Target==last.Exit && scan.Advance(finalBase)==null &&
            scan.Status.Contains("расхождение") && !scan.Status.Contains("пасс закрыт"),
            "Reverse order, preserve warnings, never click again on a stalled screen");
        scan=new PassScan();
        scan.Advance(ListPage(2,1,29));
        scan.Advance(menu);
        Check(scan.Advance(ListPage(1,1,42))==null && scan.Status.Contains("кнопка выхода не найдена"),
            "No blind click without a verified cross");
        using(var image=new Bitmap(1920,1080)) {
            using(var g=Graphics.FromImage(image)) using(var pen=new Pen(Color.Black,6)) {
                g.Clear(Color.FromArgb(21,105,80));
                Check(PassScan.Page.FindExit(image,1).IsEmpty,"Header alone is insufficient");
                g.DrawLine(pen,1871,31,1889,49);
                Check(PassScan.Page.FindExit(image,1).IsEmpty,"Single diagonal is insufficient");
                g.DrawLine(pen,1871,49,1889,31);
                Check(PassScan.Page.FindExit(image,1)==last.Exit,"Pass exit icon");
                g.Clear(Color.Black);
                Check(PassScan.Page.FindExit(image,1).IsEmpty,"No exit on a dark overlay");
            }
        }
        scan=new PassScan();
        scan.Advance(ListPage(1,1,9));
        scan.Advance(ListPage(1,1,9));
        Check(scan.Advance(ListPage(1,1,9))==null && scan.Ended && scan.Count==9,"Stalled wheel");
        scan=new PassScan();
        scan.Advance(menu);
        Check(scan.Advance(ListPage(1,1,9))==null && scan.Ended,"Wrong calendar");
        scan=new PassScan();
        scan.Advance(ListPage(1,1,8));
        Check(scan.Advance(ListPage(1,10,42)).Wheel>0,"Missing number triggers second pass");
        Check(scan.Advance(ListPage(1,1,9)).Wheel==-1,"Retry with shorter steps");
        scan.Stop("Esc");
        Check(scan.Advance(menu)==null && scan.Confirmed==null,"Stop is final");
        scan=new PassScan();
        var partial=ListPage(1,1,9);
        partial.Rows[3]=45;
        partial.Links[3]=new Point(1249,570);
        Check(scan.Advance(partial).Target==partial.Links[3],"Open partial goal");
        var card=new PassScan.Page {Branch=1,Card=3,Close=new Point(1559,157),
            Message="pass\textra\t3\tsteps\t2\t8"};
        Check(scan.Advance(card).Target==card.Close && scan.Confirmed==card.Message,"Import details");
        Check(scan.Advance(partial).Wheel<0,"Do not reopen the same card");

        // Первая частично выполненная карточка в обычной ветке. При
        // наведении знак закрытия темнеет, но номер задания не меняется.
        scan=new PassScan();
        scan.Advance(ListPage(2,1,9));
        var next=ListPage(2,4,12);
        next.Rows[12]=90;
        next.Links[12]=new Point(1249,1026);
        Check(scan.Advance(next).Target==next.Links[12] && scan.Count==12,"Reach 12/71");
        var detail=new PassScan.Page {Branch=2,Card=12,Close=new Point(1559,157),
            Bar=new Rectangle(128,177,929,125),Message="pass\tbase\t12\tsteps\t6\t12"};
        var close=scan.Advance(detail);
        Check(close.Target==detail.Close && scan.Step=="закрытие №12","Close task 12");
        using(var cold=new Bitmap(1920,1080)) {
            using(var g=Graphics.FromImage(cold)) {
                g.Clear(Color.FromArgb(8,41,61));
                g.DrawString("MMXXVII / Задание 12",SystemFonts.DefaultFont,Brushes.White,400,183);
                g.DrawString("Поймать двенадцать видов рыбы",SystemFonts.DefaultFont,Brushes.White,400,204);
                g.DrawLine(Pens.White,1553,151,1565,163);
                g.DrawLine(Pens.White,1553,163,1565,151);
            }
            using(var hot=new Bitmap(cold)) {
                using(var g=Graphics.FromImage(hot)) {
                    g.FillEllipse(Brushes.White,1537,135,44,44);
                    g.DrawLine(Pens.Black,1553,151,1565,163);
                    g.DrawLine(Pens.Black,1553,163,1565,151);
                }
                Check(detail.Matches(cold,close.Target,false) && !detail.Matches(hot,close.Target,false),"Icon changed");
                Check(detail.AfterHover(cold,hot,close.Target,false),"Same task after hover");
                Check(!detail.AfterHover(cold,hot,new Point(100,50),false),"Wrong target");
                using(var g=Graphics.FromImage(hot)) g.FillRectangle(Brushes.Black,380,174,550,51);
                Check(!detail.AfterHover(cold,hot,close.Target,false),"Missing task header");
            }
        }
        Check(scan.Advance(next).Wheel<0 && scan.Count==12,"Continue after first detail");
        Check(scan.Advance(ListPage(2,7,15)).Wheel<0 && scan.Count==15,"Pass former stop at 12/71");
    }

    static void CheckPassCard() {
        CheckPassScan();
        using(var badge=new Bitmap(64,64))
        using(var g=Graphics.FromImage(badge))
        using(var pen=new Pen(Color.Lime,5)) {
            g.DrawArc(pen,10,10,44,44,-90,330);
            int arc=PassOverview.Progress(badge,32,32,1);
            Check(arc>=161 && arc<=169,"11/12 arc overlaps check area but is not a check");
            g.FillEllipse(Brushes.Lime,42,42,14,14);
            Check(PassOverview.Progress(badge,32,32,1)==180,"Completion badge inside the ring");
        }
        Check(PassCard.Read(Lines("MMXXVII / Задание 17","Состояние","Поймано рыбы общей массой 3,5 кг"))==
            "pass\tbase\t17\tgrams\t3500\t30000","Weight from opened pass card");
        using(var frame=new Bitmap(1000,250)) {
            var ocr=new Reader();
            var rows=new List<Row>{new Row("+ 12/55 а 3/7",772,56,162,18)};
            Check(PassOverview.Read(rows,frame,ocr)==null,"No pass banner");
            using(var g=Graphics.FromImage(frame))
            using(var b=new SolidBrush(Color.FromArgb(35,87,125))) g.FillRectangle(b,32,35,930,125);
            Check(PassOverview.Read(rows,frame,ocr)=="season\tbase\t12\t55\t3\t7","Normal score");
            using(var g=Graphics.FromImage(frame))
            using(var b=new SolidBrush(Color.FromArgb(159,54,54))) g.FillRectangle(b,32,35,930,125);
            Check(PassOverview.Read(rows,frame,ocr)==null,"Reject mixed tracks");
            rows=new List<Row>{new Row("+ 13/90",769,61,78,17),new Row("а 3/11",871,60,67,19)};
            Check(PassOverview.Read(rows,frame,ocr)=="season\textra\t13\t90\t3\t11","Extra score");
        }
        Check(PassCard.Read(Lines("ММХХШ: ЭКСТРА Заданиеб / Лёгкое / 1 очко","Состояние","Задание выполнено"))==
            "pass\textra\t6\tdone\t1\t1","Small extra title");
        Check(PassCard.Read(Lines("MMXXVII ЭКСТРА / Задание 1 1 / Средней сложности 2 очка","Состояние","Выполнено 1 из З шагов"))==
            "pass\textra\t11\tsteps\t1\t3","Spaced quest number");
        foreach(var state in new[]{"Выполнено 1 1 из 12 шагов","Выполнено 11 из 1 2 шагов","Выполнено 1 1 / 1 2"})
            Check(PassCard.Read(Lines("MMXXVII ЭКСТРА / Задание 10","Состояние",state))==
                "pass\textra\t10\tsteps\t11\t12","Spaced step counter");
        var partial=Lines("MMXXVII ЭКСТРА / Задание 32","Состояние","Выполнено 10 из 14 шагов");
        Check(PassCard.Read(partial)=="pass\textra\t32\tsteps\t10\t14","Progress before scrolling to the catch");
        var net=new List<Row>{new Row("Садок",10,10,90,20),
            new Row("Ёрш",30,180,60,16),new Row("28 г",30,158,55,16),
            new Row("Окунь",260,180,72,16),new Row("101 г",260,205,50,16),
            new Row("Ёрш",30,390,60,16),new Row("34 г",30,417,55,16)};
        Check(Keepnet.Read(net)=="keepnet\tЁрш|28","Keepnet small species once, same column");
        net.RemoveAt(0);
        Check(Keepnet.Read(net)==null,"Do not import ordinary catch as keepnet");
        net.Insert(0,new Row("Садок",10,10,90,20));
        net.RemoveRange(5,2);
        net.Add(new Row("80 г",30,222,55,16));
        Check(Keepnet.Read(net)==null,"Ambiguous keepnet weight");
        var card=Lines("MMXXVll ЭКСТРА / Задание 10 / Средней сложности / 2 очка",
            "Поймать на водоёме оз. Лосиное 12 видов рыбы","Состояние","Выполнено 2 из 12 шагов",
            "Доросома северная","Масса: 700 г Длина: 34 см Водоём: оз. Лосиное Оснастка: Глухая Наживка: Червь навозный",
            "Солнечник синежаберный","Масса:8З0г Длина: 36 см Водоём: оз. Лосиное Оснастка: Глухая Наживка: Червь навозный");
        var message=PassCard.Read(card);
        Check(message=="pass\textra\t10\tsteps\t2\t12\tДоросома северная|700|losinoe|Глухая|Червь навозный|34\tСолнечник синежаберный|830|losinoe|Глухая|Червь навозный|36","Two fish from pass");
        var cache=new PassCard();
        var now=DateTime.UtcNow;
        Check(cache.Confirm(message,now)==null && cache.Confirm(message,now.AddSeconds(1))==message
            && cache.Confirm(message,now.AddSeconds(2))==null,"Two frames, single event");
        Check(PassCard.Read(Lines("MMXXVII / Задание 1 / 1 очко","Состояние","Выполнено"))==
            "pass\tbase\t1\tdone\t1\t1","Normal pass");
        Check(PassCard.Read(Lines("MMXXVII ЭКСТРА / Задание 27","Состояние","Выполнено 650 г из 1 кг"))==
            "pass\textra\t27\tgrams\t650\t1000","Cumulative weight");
        Check(PassCard.Read(Lines("Задание 10","Состояние","Выполнено"))==null,"Missing season");
        Check(PassCard.Read(Lines("MMXXVII ЭКСТРА / Задание 1","Состояние","Выполнено 3 из 2 шагов"))==null,"Bad progress");
        Check(Reader.Parse(card)==null && WaterTracker.Detect(card,1000,800,true)=="","Pass is not live catch or water");
    }

    static void CheckLogWater(string log,string signature) {
        const string move="Unloading 5 Unused Serialized files (Serialized files now loaded: 0)\r\n";
        const string warning="BoxCollider does not support negative scale or size.\r\n";
        const string scene=move+
            "A scripted object (probably RF4.Client.Test.Benchmark?) has a different serialization layout when loading.\r\n"+
            warning+warning+"Unloading 8 Unused Serialized files (Serialized files now loaded: 0)\r\n"+
            "Unloading 216 unused Assets to reduce memory usage. Loaded Objects now: 72889.\r\n";
        var water=new WaterTracker();
        File.WriteAllText(log,scene+signature);
        var tail=new LogTail(log,new RodTracker(),water);
        Check(tail.Poll().Count==0 && water.Slug=="vyunok" && !water.ReadScreen,"Late start on Vyunok");
        water.Choose("belaya");
        Check(water.Slug=="belaya","Manual overrides log");
        water.Choose(null);
        Check(water.Slug=="vyunok","Restore log without waiting for travel");
        File.AppendAllText(log,signature+move+signature);
        var hits=tail.Poll();
        Check(hits.Count==2 && hits[0].Water=="vyunok" && hits[0].Source.StartsWith("Player.log") &&
            hits[1].Water=="" && water.Slug=="" && water.ReadScreen,"Per-signal location when traveling");
        water.SetLogOnly(true);
        Check(!water.ReadScreen && !water.Observe("kuori",DateTime.UtcNow),"No fallback in log-only mode");
        foreach(string other in new[]{scene.Replace(warning,""),scene.Replace("72889","44466"),
            scene.Replace("8 Unused","24 Unused"),scene.Replace("Benchmark","Other")}) {
            File.AppendAllText(log,other);
            tail.Poll();
            Check(water.Slug=="","Reject partial match");
        }
        string second=scene.Replace("72889","73105");
        File.AppendAllText(log,second.Substring(0,second.Length-4));
        tail.Poll();
        Check(water.Slug=="","Wait for completed location");
        File.AppendAllText(log,second.Substring(second.Length-4));
        tail.Poll();
        Check(water.Slug=="vyunok","Revisit");
        File.AppendAllText(log,"Game server disconnected: Close connection invocation\r\n");
        tail.Poll();
        Check(water.Slug=="","Clear on disconnect");
        File.WriteAllText(log,scene);
        tail.Poll();
        Check(water.Slug=="vyunok","Read replacement log");
        File.WriteAllText(log,"Product name: RussianFishing4\r\n");
        tail.Poll();
        Check(water.Slug=="","No stale water after rotation");
        string lake=move+string.Concat(Enumerable.Repeat("Renderer '' is registered with more than one LODGroup.\r\n",6))+
            "BirdDomainManager Awake\r\nBirdDomainManager Awake 2\r\nUnloading 24 Unused Serialized files (Serialized files now loaded: 0)\r\n"+
            "Unloading 215 unused Assets to reduce memory usage. Loaded Objects now: 44643.\r\n";
        File.AppendAllText(log,lake+signature+move+signature);
        hits=tail.Poll();
        Check(hits.Count==2 && hits[0].Water=="losinoe" && hits[1].Water=="","Losinoe before travel only");
        File.AppendAllText(log,lake.Replace("LODGroup","other"));
        tail.Poll();
        Check(water.Slug=="","No lake from object count alone");
        File.WriteAllText(log,lake.Replace("44643","44466"));
        tail.Poll();
        Check(water.Slug=="losinoe","Restore lake on attach");
        File.AppendAllText(log,"Shutdown TerminateApp\r\n");
        tail.Poll();
        Check(water.Slug=="","No stale lake after exit");
        string belaya=scene.Replace(warning,"").Replace("8 Unused","15 Unused").Replace("72889","82138");
        const string first="2026.12.26 03:18:07.236+03:00 status\r\n";
        const string last="2026.12.26 03:25:33.512+03:00 status\r\n";
        File.WriteAllText(log,belaya+first+signature+signature+last+signature+move+last);
        Check(tail.Poll().Count==0 && water.Slug=="" && tail.Visits.Single().EndsWith("|2|belaya"),
            "Restore only bracketed Belaya signals and never replay catches");
        File.AppendAllText(log,belaya+signature+move+signature);
        hits=tail.Poll();
        Check(hits.Count==2 && hits[0].Water=="belaya" && hits[1].Water=="","Belaya live and travel");
        foreach(string other in new[]{belaya.Replace("Benchmark","Other"),belaya.Replace("82138","63818"),
            belaya.Replace("15 Unused","19 Unused"),belaya.Replace("Unloading 15",warning+"Unloading 15")}) {
            File.AppendAllText(log,other);
            tail.Poll();
            Check(water.Slug=="","Reject partial Belaya signature");
        }
        File.WriteAllText(log,scene.Replace("72889","72471"));
        tail.Poll();
        Check(water.Slug=="vyunok" && tail.Visits.Count==0,"Vyunok after cold start and rotation");
        File.AppendAllText(log,lake.Replace("44643","43923"));
        tail.Poll();
        Check(water.Slug=="losinoe","Losinoe after cold start");
        File.AppendAllText(log,move+"BirdDomainManager Awake\r\n"+warning+
            "Unloading 7 Unused Serialized files (Serialized files now loaded: 0)\r\n"+
            "Unloading 89 unused Assets to reduce memory usage. Loaded Objects now: 93955.\r\n");
        tail.Poll();
        Check(water.Slug=="komarinoe","Komarinoe without personal samples");
    }

    static void CheckWaterCatalogue(string tmp) {
        var w=new WaterTracker(Path.Combine(tmp,"catalogue"));
        w.SetLogOnly(true);
        Action<string,int,string> expect=(shape,objects,slug)=>{
            w.Reset(new WaterSignature(shape,objects));
            Check(w.Slug==slug && w.Learned=="" && !w.ReadScreen,"Water catalogue "+shape+" "+objects);
        };
        expect("10:0:0:0:0",201300,"old_burg");
        expect("9:0:0:0:0",41200,"kuori");
        expect("13:1:0:0:0",147000,"bear");
        expect("11:1:5:8:0",301309,"volkhov");
        expect("17:1:0:0:0",57314,"donets");
        expect("17:1:0:0:0",233410,"amber");
        expect("17:1:0:0:0",140000,"");
        expect("14:1:12:0:0",388800,"sura");
        expect("12:1:1:0:0",80800,"ladoga");
        expect("20:0:0:0:0",29000,"archipelago");
        expect("15:1:3:8:0",47535,"ahtuba");
        expect("15:1:0:0:0",47535,"");
        expect("24:0:0:6:1",45213,"losinoe");
        expect("24:0:0:6:1",50000,"");
        expect("9:0:0:0:0",41423,"kuori");
        w.Learn(w.Ticket,"sura");
        w.Reset(new WaterSignature("9:0:0:0:0",41423));
        Check(w.Slug=="sura","Personal sample overrides built-in catalogue");
        w.Forget("sura");
        Check(w.Slug=="kuori","Catalogue restored after removing a personal sample");
    }

    static void CheckLearning(string tmp,string signature) {
        string folder=Path.Combine(tmp,"learn");
        string log=Path.Combine(tmp,"learning.log");
        const string move="Unloading 5 Unused Serialized files (Serialized files now loaded: 0)\r\n";
        const string profile="BirdDomainManager Awake\r\n"+
            "Unloading 24 Unused Serialized files (Serialized files now loaded: 0)\r\n"+
            "Unloading 222 unused Assets to reduce memory usage. Loaded Objects now: 44466.\r\n";
        File.WriteAllText(log,move+"Unloading 8387 unused Assets to reduce memory usage. Loaded Objects now: 8468.\r\n");
        var w=new WaterTracker(folder);
        w.SetLogOnly(true);
        var t=new LogTail(log,new RodTracker(),w);
        t.Poll();
        Check(w.Ticket=="" && w.Learned=="" && !w.ReadScreen,"Do not train on transition");
        File.AppendAllText(log,profile);
        t.Poll();
        string ticket=w.Ticket;
        Check(ticket!="" && w.Slug=="","Ready for a new water");
        w.Learn(ticket,"belaya");
        Check(w.Auto && w.Slug=="belaya" && w.Learned=="belaya","First label without locking automatic mode");
        w.Learn(ticket,"kuori");
        Check(w.Learned=="kuori" && w.Slug=="kuori","Correct label before moving");
        w.Learn(ticket,"kuori");
        Check(File.ReadAllLines(Path.Combine(folder,"waters-v1.tsv")).Length==1,"Deduplicate");
        File.AppendAllText(log,move+profile.Replace("44466","44601")+signature);
        var hit=t.Poll().Single();
        Check(hit.Water=="kuori" && hit.Source.StartsWith("Player.log"),"Learned water at signal");
        w.Learn(ticket,"bear");
        Check(w.Learned=="kuori" && w.Slug=="kuori","Reject stale selection after move");
        w=new WaterTracker(folder);
        w.SetLogOnly(true);
        t=new LogTail(log,new RodTracker(),w);
        Check(t.Poll().Count==0 && w.Slug=="kuori" && !w.ReadScreen,"Restart on learned water");
        foreach(var different in new[]{profile.Replace("44466","56789"),profile.Replace("24 Unused","23 Unused"),
            profile.Replace("BirdDomainManager Awake","")}) {
            File.AppendAllText(log,move+different);
            t.Poll();
            Check(w.Slug=="","Reject unrelated scenes");
        }
        File.AppendAllText(log,move+profile.Replace("44466","44404"));
        t.Poll();
        w.Learn(w.Ticket,"sura");
        Check(w.Slug=="sura" && w.Auto,"Current correction takes priority");
        File.AppendAllText(log,move+profile);
        t.Poll();
        Check(w.Slug=="" && w.Notice.Contains("несколько"),"Do not guess on ambiguous visits");
        w.Forget("sura");
        Check(w.Slug=="kuori" && w.Learned=="kuori","Forget mistaken label");
        w.Forget("kuori");
        Check(w.Learned=="" && w.Slug=="" && new WaterTracker(folder).Learned=="","Persist removals");
        File.AppendAllText(log,"Shutdown TerminateApp\r\n");
        t.Poll();
        Check(w.Ticket=="","No learning after shutdown");
        File.WriteAllText(Path.Combine(folder,"waters-v1.tsv"),"damaged");
        w=new WaterTracker(folder);
        Check(w.Notice!="" && w.Learned=="","Unreadable memory handled safely");
        Console.WriteLine("Water learning, restart, correction, travel and conflict tests passed");
    }

    static void CheckCommunity(string tmp) {
        string folder=Directory.CreateDirectory(Path.Combine(tmp,"community")).FullName;
        var w=new WaterTracker(folder);
        w.SetLogOnly(true);
        string file=Path.Combine(folder,"waters-community.tsv");
        var scene=new WaterSignature("21:0:0:8:0",26400);
        w.Reset(scene);
        foreach(int votes in new[]{1,2,3}) {
            File.WriteAllText(file,"kuori\t21:0:0:8:0\t26500\t"+votes+"\n");
            w.RefreshShared();
            if(votes<3) Check(w.Slug=="" && w.Notice.Contains("Куори"),"Suggest only, no automatic credit");
            else Check(w.Slug=="kuori" && w.Source=="Общая база · 3","Three matching installations");
        }
        Check(new WaterTracker(folder).Learned=="","Never copy suggestions to local training");
        File.AppendAllText(file,"sura\t21:0:0:8:0\t26370\t1\n");
        w.RefreshShared();
        Check(w.Slug=="" && w.Notice.Contains("несколько"),"Abstain on conflicting community labels");
        w.Learn(w.Ticket,"belaya");
        w.RefreshShared();
        Check(w.Slug=="belaya" && w.Source=="Вручную","Manual selection overrides community");
        w=new WaterTracker(folder);
        w.Reset(scene);
        Check(w.Slug=="belaya" && w.Source.StartsWith("Player.log"),"Local memory wins on next visit");
        w.Forget("belaya");
        File.WriteAllText(file,"kuori\t21:0:0:8:0\t26500\t3\n");
        w.RefreshShared();
        Check(w.Slug=="kuori","Re-evaluate current scene");
        File.WriteAllText(file,"");
        w.RefreshShared();
        Check(w.Slug=="","Revocation applies without restart");
        File.WriteAllText(file,"kuori\t21:0:0:8:0\t26500\t3\n");
        File.SetLastWriteTimeUtc(file,DateTime.UtcNow.AddDays(-8));
        w.RefreshShared();
        Check(w.Slug=="","Stale snapshots are ignored");
        Console.WriteLine("Shared waters: suggestions, quorum, conflicts, priority, withdrawal passed");
    }

    static string SelectItem(int id,string model,bool success=true) {
        return "Context:ItemToHands OUT: 00000000-0000-0000-0000-"+id.ToString("D12")+
               "/"+model+"/"+success+"\r\n";
    }

    static void CheckRods(string log,string signature) {
        var first=SelectItem(1,"feeder_10126_FD370");
        var second=SelectItem(2,"feeder_10126_FD370");
        var spin=SelectItem(3,"spin_10003_S60L");
        var tracker=new RodTracker();
        File.WriteAllText(log,first+signature+second.Substring(0,30));
        var tail=new LogTail(log,tracker);
        Check(tail.Poll().Count==0,"History is not a new catch");
        Check(tail.Earlier==1 && tail.EarlierPoles==0,"Count earlier feeder separately");
        File.AppendAllText(log,second.Substring(30)+SelectItem(3,"spin_10003_S60L",false)+signature+
            spin+signature+first+signature+second);
        var hits=tail.Poll();
        Check(hits.Count==3 && hits[0].Rod.Caption=="Фидер FD370 №2" &&
            hits[1].Rod.Caption=="Спиннинг S60L №1" && hits[2].Rod.Caption=="Фидер FD370 №1","Per-signal selection");
        File.AppendAllText(log,signature+SelectItem(4,"camp_lamp")+signature+spin+
            "2026.12.23 06:30:20.000+03:00 Game server disconnected: 1\r\n"+signature);
        var next=tail.Poll();
        Check(next.Count==3 && next[0].Rod==hits[0].Rod && next[1].Rod==Rod.Unknown && next[2].Rod==Rod.Unknown,
            "Repeated selection, non-rod, disconnect");
        File.AppendAllText(log,spin);
        tail=new LogTail(log,tracker);
        Check(tail.Poll().Count==0,"Reattach");
        File.AppendAllText(log,signature);
        Check(tail.Poll().Single().Rod==hits[1].Rod,"Restore rod after pause");
        File.WriteAllText(log,"Product name: RussianFishing4\r\n");
        Check(tail.Poll().Count==0,"Rotation");
        Check(tail.Earlier==0 && tail.EarlierPoles==0,"Discard old history after rotation");
        File.AppendAllText(log,signature);
        Check(tail.Poll().Single().Rod==Rod.Unknown,"Do not carry rod over to new log");
        File.AppendAllText(log,SelectItem(4,"tele_10012_tl16")+signature+signature);
        tail=new LogTail(log,new RodTracker());
        Check(tail.Poll().Count==0 && tail.Earlier==3 && tail.EarlierPoles==2,"Late connection counts pole signals");
        File.AppendAllText(log,signature);
        Check(tail.Poll().Count==1 && tail.Earlier==3,"Only the next catch is live");
    }

    [STAThread]
    static void Main(string[] args)
    {
        var tmp=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"FishPoint-Catch-Test-"+Guid.NewGuid().ToString("N"))).FullName;
        try {
            string log=Path.Combine(tmp,"Player.log");
            string signature=Block();
            if(args.Length>1 && File.Exists(args[1])) {
                string raw=File.ReadAllText(args[1]);
                var found=raw.Split(new[]{"\r\n\r\n"},StringSplitOptions.None)
                    .First(v=>v.StartsWith("UsePodsak 00\r\n") && v.Length==656);
                signature=found+"\r\n\r\n";
                Console.WriteLine("Using an actual RF4 signal");
            }
            CheckPassCard();
            CheckLogWater(log,signature);
            CheckWaterCatalogue(tmp);
            CheckLearning(tmp,signature);
            CheckCommunity(tmp);
            CheckRods(log,signature);
            File.WriteAllText(log,"Product name: RussianFishing4\r\n"+signature);
            Check(LogTail.Valid(log),"Not a game log");
            var logReader=new LogTail(log,new RodTracker());
            Check(logReader.Poll().Count==0,"No history");
            File.AppendAllText(log,signature.Substring(0,40));
            Check(logReader.Poll().Count==0,"No partial");
            File.AppendAllText(log,signature.Substring(40)+signature);
            Check(logReader.Poll().Count==2 && logReader.Poll().Count==0,"Two new events");
            File.WriteAllText(log,"Product name: RussianFishing4\r\n"+signature);
            Check(logReader.Poll().Count==0,"No rotated file");
            File.AppendAllText(log,signature.Replace("Fisher:", "OtherX:"));
            Check(logReader.Poll().Count==0,"Incorrect trace");
            Check(Reader.ParseGrams("1,264 кг")==1264 && Reader.ParseGrams("1.397 kg")==1397 &&
                Reader.ParseGrams("47 г")==47 && Reader.ParseGrams("15 кг")==15000 &&
                Reader.ParseGrams("878г")==878 && Reader.ParseGrams("123 см")==0,"Units");
            var simple=new List<Row>{new Row("ОКУНЬ",50,120,190,50),new Row("489 г",70,182,70,25)};
            Check(Reader.Parse(simple).Name=="Окунь" && Reader.Parse(simple).Grams==489,"Match");
            simple.Add(new Row("123 г",72,215,75,25));
            Check(Reader.Parse(simple)==null,"Reject multiple weights");
            var votes=new Votes();
            votes.Add(new Result{Name="Окунь",Grams=489});
            Check(votes.Status=="Проверить","Do not trust one frame");
            votes.Add(new Result{Name="Окунь",Grams=489});
            Check(votes.Repeated && votes.Status=="Распознано","Repeat");
            var engine=new Reader();
            CheckWater(engine,tmp);
            CheckQuickBait(engine,tmp);
            CheckGear(tmp,engine);
            using(var kg=Synthetic("Жерех","1,264 кг")) {
                var r=engine.Recognize(kg,false);
                Check(r!=null && r.Name=="Жерех" && r.Grams==1264,"Synthetic kg");
            }
            Bitmap sample=Synthetic("Окунь","489 г");
            if(args.Length>0 && File.Exists(args[0])) {
                using(var all=new Bitmap(args[0])) {
                    Check(engine.Recognize(all,false)==null,"Multiple keepnet cards");
                    int[] grams={23,117,73,47,489,60,29,878,96,28,1264,44,259,57,37,30,44,50,1397,80,40,75,36,27};
                    const string gudgeon="Пескарь обыкновенный";
                    string[] species={"Ёрш","Ёрш-носарь","Подуст","Дрейссена речная","Окунь",gudgeon,gudgeon,
                        "Голавль","Дрейссена речная",gudgeon,"Жерех",gudgeon,"Подуст",gudgeon,gudgeon,gudgeon,
                        gudgeon,gudgeon,"Жерех","Окунь",gudgeon,"Перловица",gudgeon,"Ёрш"};
                    for(int i=0;i<24;i++) {
                        using(var cropped=all.Clone(new Rectangle(40+(i%6)*246,23+(i/6)*200,222,177),PixelFormat.Format32bppArgb)) {
                            var observed=new Votes();
                            for(int pass=0;pass<6 && !observed.Repeated;pass++)
                                observed.Add(engine.Recognize(cropped,pass%3!=0,pass%3==2));
                            var r=observed.Winner;
                            Console.WriteLine(i+" "+(r==null?"-":r.Caption)+" | "+observed.Status);
                            Check(r!=null && r.Name==species[i] && r.Grams==grams[i] && observed.Repeated,"Card "+i);
                            if(i==4) {
                                sample.Dispose();
                                sample=new Bitmap(cropped);
                            }
                        }
                    }
                }
            }
            int frames=0,n=0,gearFrames=0;
            bool catching=false,menuOpen=false,clicked=false;
            int menuFrames=0;
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            using(var form=new CatchForm(delegate(RectangleF region) {
                if(!catching) {
                    if(!menuOpen) {gearFrames++;return EquipmentCard();}
                    if(clicked) return new Bitmap(920,420);
                    menuFrames++;
                    return Synthetic("Выбор наживки","Мотыль");
                }
                if(++frames==1) File.AppendAllText(log,SelectItem(2,"spin_10003_S60L"));
                return new Bitmap(sample);
            },log)) {
                CheckPassCleanup(form);
                form.Opacity=0;
                form.ShowInTaskbar=false;
                string csv="";
                var timer=new System.Windows.Forms.Timer {Interval=300};
                timer.Tick+=delegate {
                    n++;
                    if(n==1) {
                        File.AppendAllText(log,SelectItem(1,"feeder_10126_FD370"));
                        typeof(CatchForm).GetMethod("Attach",BindingFlags.NonPublic|BindingFlags.Instance).Invoke(form,new object[]{log,true});
                        csv=((Journal)Field(form,"output")).PathName;
                    }
                    if(!catching && n>1 && ((GearMemory)Field(form,"equipment")).Get(((RodTracker)Field(form,"rods")).Current)!=null) {
                        Check(frames==0,"Capture happened before signal");
                        menuOpen=true;
                        if(menuFrames>=2 && !clicked) {
                            ((QuickBait)Field(form,"quick")).Click(new Point(295,153),DateTime.Now);
                            clicked=true;
                        }
                        var current=((GearMemory)Field(form,"equipment")).Get(((RodTracker)Field(form,"rods")).Current);
                        if(current.Bait=="Мотыль") {
                            catching=true;
                            File.AppendAllText(log,signature);
                        }
                    }
                    if((int)Field(form,"accepted")==1 || n>38) {
                        timer.Stop();
                        using(var b=new Bitmap(form.Width,form.Height)){
                            form.DrawToBitmap(b,new Rectangle(Point.Empty,b.Size));
                            b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"Catch-Test.png"));
                        }
                        form.Close();
                    }
                };
                timer.Start();
                Application.Run(form);
                var rows=File.ReadAllLines(csv);
                Console.WriteLine(string.Join("\n",rows)+"\nFrame count: "+frames);
                Check(rows.Length==2 && rows[0].Contains(";Удилище по логу;Код удилища;") &&
                    rows[1].Contains(";Окунь;489;Распознано;Фидер FD370 №1;feeder_10126_FD370;Мотыль;Быстрое меню (по щелчку);") &&
                    rows[1].Contains(";Простая донная;") && rows[1].Contains(";Express Fishing Super Line - 3lb;") && frames>=2 && gearFrames>=2,
                    "End to end, quick switch and switching rods during OCR");
                File.Delete(csv);
                sample.Dispose();
            }
            Console.WriteLine("FishPoint Catch tests passed");
        } finally {Directory.Delete(tmp,true);}
    }
}
