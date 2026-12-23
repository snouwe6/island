# again.py ISLAND: does typing still work for a second island on the same keyboard? And after a click in the search box?
import json,os,subprocess as s,sys,time
I=sys.argv[1]; r=lambda *a:s.run(a,capture_output=True,text=True).stdout.strip(); st=lambda:json.loads(r(I,"msg","state")); bad=0
def ok(n,y,m=""):
    global bad; print("ok  " if y else "FAIL",n,m); bad+=not y
def to(x,y): r("wlrctl","pointer","move","-4000","-4000"); r("wlrctl","pointer","move",str(x),str(y)); time.sleep(.2)
# ONE keyboard for the whole test, as on a real laptop: it types ab at 3 s and cd at 6 s and ef at 8 s
k=s.Popen(["wtype","-k","Shift_L","-s","3000","ab","-s","3000","cd","-s","2000","ef","-s","2000","-k","Shift_L"]); t=time.time(); at=lambda x: time.sleep(max(0,t+x-time.time()))
time.sleep(.3); p=s.Popen([I]); time.sleep(.6); r(I,"msg","open"); at(3.6); ok("the first island hears the keyboard",st()["query"]=="ab",repr(st()["query"])); r(I,"msg","quit"); p.wait(3)
p=s.Popen([I]); time.sleep(.6); r(I,"msg","open"); at(6.6); a=st(); ok("a second island hears the same keyboard",a["query"]=="cd",(a["query"],"keyboard",a["keyboard"]))
to(720,6+110); r("wlrctl","pointer","click","left"); at(8.8); a=st(); ok("typing works after a click in the search box",a["query"].endswith("ef"),(a["query"],"keyboard",a["keyboard"],"open",a["open"]))
r(I,"msg","quit"); k.terminate(); print("ALL OK" if not bad else f"{bad} FAILED")
