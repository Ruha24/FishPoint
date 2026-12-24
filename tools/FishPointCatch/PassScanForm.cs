using System;
using System.Drawing;
using System.IO;
using System.Threading.Tasks;

namespace FishPointCatch
{
    internal sealed partial class CatchForm
    {
        PassScan passScan;
        IntPtr scanGame;
        DateTime scanUntil,nextScan;
        string scanKey;
        int unstable;

        // Только последний запуск, без кадров, названий рыбы и данных аккаунта.
        void ScanLog(string text,bool reset=false) {
            if(string.IsNullOrEmpty(embeddedFolder)) return;
            try {
                var path=Path.Combine(embeddedFolder,"pass-scan.log");
                using(var writer=new StreamWriter(path,!reset)) {
                    writer.WriteLine(DateTime.Now.ToString("HH:mm:ss.fff")+" "+text);
                }
            } catch(IOException) {} catch(UnauthorizedAccessException) {}
        }

        void BeginPassScan(string command) {
            if(passScan!=null || exitRequested) return;
            if(failed || paused || !Enabled || busy) {
                channel.WriteLine("scan\tstop\tЗапись приостановлена или занята. Проверь вкладку «Улов».");
                return;
            }
            gearTicket++;
            quick.Reset();
            passScan=new PassScan(command);
            scanGame=IntPtr.Zero;
            scanUntil=DateTime.UtcNow.AddSeconds(45);
            nextScan=DateTime.MinValue;
            scanKey=null;
            unstable=0;
            ScanLog("Начало сканирования",true);
            channel.WriteLine("scan\trunning\tПерейди в РР4 и открой новогодние задания. Отпусти мышь. Esc — остановить.");
        }

        void EndPassScan(string reason) {
            if(passScan==null) return;
            if(!passScan.Ended) passScan.Stop(reason);
            ScanLog(passScan.Status);
            if(!closing && !exitRequested) channel.WriteLine("scan\tstop\t"+passScan.Status);
            passScan=null;
            scanKey=null;
            scanGame=IntPtr.Zero;
            // Снимки обрабатываются только в памяти. После последней страницы
            // освобождаем и резервный буфер OCR, даже если игра остаётся активной.
            if(gearReader!=null) gearReader.ReleaseBuffer();
            pass.Confirm(null,DateTime.UtcNow);
        }

        bool CanScan(PassScan scan) {
            if(scan!=passScan || closing || exitRequested) return false;
            if(busy || failed || paused || !Enabled || ScreenGrab.ScanInterrupted(scanGame)) {
                EndPassScan("Сканирование прервано");
                return false;
            }
            if(DateTime.UtcNow>scanUntil) {
                EndPassScan(scan.Started?"Время сканирования истекло":"Не найден открытый пасс РР4");
                return false;
            }
            return true;
        }

        async void CheckPassScan() {
            var scan=passScan;
            if(!CanScan(scan) || scanningGear || DateTime.UtcNow<nextScan) return;
            scanningGear=true;
            try {
                nextScan=DateTime.UtcNow.AddMilliseconds(350);
                using(var bmp=grab(RectangleF.Empty)) {
                    if(bmp==null) {
                        if(scan.Started) EndPassScan("Окно игры недоступно");
                        scanKey=null;
                        return;
                    }
                    var game=ScreenGrab.ActiveGame;
                    if(game==IntPtr.Zero) return;
                    if(gearReader==null) gearReader=new Reader();
                    var page=await Task.Run(()=>scan.ReadPage(bmp,gearReader));
                    if(!CanScan(scan)) return;
                    if(game!=ScreenGrab.ActiveGame || (scanGame!=IntPtr.Zero && game!=scanGame)) {
                        EndPassScan("Окно игры сменилось");
                        return;
                    }
                    if(page==null || page.Key!=scanKey) {
                        scanKey=page==null?null:page.Key;
                        if(scan.Started && ++unstable>=8) EndPassScan("Не удалось подтвердить экран · "+scan.WaitingFor);
                        return;
                    }
                    // Два одинаковых чтения перед каждым действием. После
                    // перехода распознаём экран заново, без очереди кликов.
                    if(!scan.Started) {
                        scanGame=game;
                        scanUntil=DateTime.UtcNow.AddMinutes(12);
                    }
                    scanKey=null;
                    unstable=0;
                    var move=scan.Advance(page);
                    ScanLog("Ветка "+page.Branch+" · "+scan.Count+"/71 · "+scan.Step+
                        (page.Card>0 ? " · "+scan.Status+(scan.Confirmed==null?" · нет данных":" · данные прочитаны") : ""));
                    if(scan.Confirmed!=null) channel.WriteLine(scan.Confirmed);
                    if(move==null) { EndPassScan(scan.Status); return; }
                    channel.WriteLine("scan\trunning\t"+scan.Status+" · Esc — остановить");
                    if(!page.Matches(bmp,move.Target,move.Wheel!=0)) {
                        EndPassScan("Элемент не найден · "+scan.Step);
                        return;
                    }
                    string error=ScreenGrab.PassInput(game,move.Target,move.Wheel,true);
                    if(error!=null) { EndPassScan(error+" · "+scan.Step); return; }
                    await Task.Delay(130);
                    if(!CanScan(scan)) return;
                    using(var current=grab(RectangleF.Empty)) {
                        if(current==null) error="Окно игры недоступно";
                        else if(current.Size!=bmp.Size) error="Изменился размер окна";
                        else if(!page.AfterHover(bmp,current,move.Target,move.Wheel!=0)) error="Изменилась страница пасса";
                        else error=ScreenGrab.PassInput(game,move.Target,move.Wheel,false);
                        if(error!=null) { EndPassScan(error+" · "+scan.Step); return; }
                    }
                    ScanLog("Ввод отправлен · "+scan.Step);
                    nextScan=DateTime.UtcNow.AddMilliseconds(600);
                }
            } catch(Exception ex) {
                if(scan==passScan) {
                    ScanLog(ex.GetType().Name+" · "+scan.WaitingFor);
                    EndPassScan("Не удалось прочитать пасс РР4 · "+scan.WaitingFor);
                }
            } finally {
                // Отмена могла прийти во время фонового распознавания кадра.
                if(scan!=passScan && gearReader!=null) gearReader.ReleaseBuffer();
                scanningGear=false;
            }
        }
    }
}
