// Standalone fake-core tests: no QQ process or sl.so is used.
#include "../crates/penguinfx-trans/src/trans.cpp"
#include <cassert>
#include <atomic>
#include <poll.h>
#include <iostream>
#include <signal.h>

namespace {
std::atomic<int> mode{0}, calls{0};
std::atomic<uint64_t> fake_uin{0};
std::mutex pending_mu; pfx_reply_cb pending_cb=nullptr; void* pending_user=nullptr;
int fake_send(const uint8_t* body,size_t len,pfx_reply_cb cb,void* user){
    assert(body||!len);++calls;
    if(mode==2)return -38;
    if(mode==1){std::lock_guard<std::mutex> lk(pending_mu);pending_cb=cb;pending_user=user;return 0;}
    if(mode==3){cb(0,"",nullptr,MAX_BODY+1,user);return 0;}
    if(mode==4){std::string large(MAX_MSG+1,'m');cb(0,large.c_str(),nullptr,0,user);return 0;}
    if(mode==5){cb(0,"",nullptr,1,user);return 0;}
    cb(0,"ok",body,len,user);return 0; // deliberately synchronous
}
void complete(){
    pfx_reply_cb cb;void* user;
    {std::lock_guard<std::mutex> lk(pending_mu);cb=pending_cb;user=pending_user;pending_cb=nullptr;pending_user=nullptr;}
    assert(cb);cb(0,"async",nullptr,0,user);
}
bool readable(int fd){pollfd p{fd,POLLIN,0};int n;do{n=poll(&p,1,40);}while(n<0&&errno==EINTR);assert(n>=0);return n>0;}
Frame receive(int fd){Frame f;assert(read_frame(fd,f));return f;}
struct Client {
    int peer,server; std::thread worker;
    explicit Client(bool control=true){
        int pair[2];assert(socketpair(AF_UNIX,SOCK_STREAM,0,pair)==0);server=pair[0];peer=pair[1];
        timeval tv{3,0};assert(setsockopt(peer,SOL_SOCKET,SO_RCVTIMEO,&tv,sizeof(tv))==0);
        worker=std::thread(handle_client,server,control);
        assert(receive(peer).op==OP_HELLO);Frame login=receive(peer);
        assert(login.op==OP_LOGIN_STATE&&login.value0==fake_uin);
        assert(login.msg==std::to_string(fake_uin.load()));
        assert(login.status==(fake_uin?1:0));assert(login.flags==(fake_uin?4u:0u));
    }
    void disconnect(){if(peer>=0){shutdown(peer,SHUT_RDWR);close(peer);peer=-1;}if(worker.joinable())worker.join();}
    ~Client(){disconnect();}
    void request(const std::string& cmd="Echo",const std::vector<uint8_t>& body={},uint16_t op=OP_SEND_REQUEST,uint32_t flags=0){
        assert(send_frame(peer,op,42,0,flags,0,cmd,"",body));
    }
    void error(){Frame f=receive(peer);assert(f.op==OP_ERROR&&f.rid==42);assert(!readable(peer));}
    void ack(){Frame f=receive(peer);assert(f.op==OP_SEND_ACK&&f.rid==42);}
};
std::vector<uint8_t> header(uint32_t cl,uint32_t ml,uint32_t bl){
    std::vector<uint8_t> b;wr32(b,MAGIC);wr16(b,VERSION);wr16(b,OP_SEND_REQUEST);
    wr32(b,42);wr32(b,0);wr32(b,0);wr32(b,cl);wr32(b,ml);wr32(b,bl);wr64(b,0);return b;
}
}

extern "C" uint64_t pfx_core_uin(){return fake_uin;}
extern "C" int pfx_core_send_cmd(const char* cmd,const uint8_t* body,size_t len,pfx_reply_cb cb,void* user){assert(cmd&&*cmd);return fake_send(body,len,cb,user);}
extern "C" int pfx_core_send_oidb(uint32_t cmd,uint32_t sub,const uint8_t* body,size_t len,pfx_reply_cb cb,void* user){assert(cmd==1&&sub==2);return fake_send(body,len,cb,user);}

int main(){
    alarm(30);g_pid=getpid();g_dir="/offline";
    {Client c;c.request();c.ack();auto f=receive(c.peer);assert(f.op==OP_SEND_REPLY&&f.body.empty()&&f.msg=="ok");}
    {Client c;c.request("Echo",{1,2,3});c.ack();auto f=receive(c.peer);assert(f.op==OP_SEND_REPLY&&f.body==std::vector<uint8_t>({1,2,3}));}
    {fake_uin=123456;Client c(false);c.request();c.error();fake_uin=0;}
    {Client c;int before=calls;c.request("");c.error();c.request(std::string("a\0b",3));c.error();
        c.request("PenguinFX.SendOidb",{1});c.error();c.request("Echo",{},99);c.error();c.request("Echo",{},OP_SEND_REQUEST,1);c.error();assert(calls==before);}
    {mode=2;Client c;c.request();c.error();mode=0;}
    {mode=1;Client c;c.request();c.ack();assert(!readable(c.peer));complete();auto f=receive(c.peer);assert(f.op==OP_SEND_REPLY&&f.msg=="async");mode=0;}
    {mode=1;Client c;c.request();c.ack();int old=c.server;c.disconnect();
        int pair[2];assert(socketpair(AF_UNIX,SOCK_STREAM,0,pair)==0);
        if(pair[1]==old)std::swap(pair[0],pair[1]);
        if(pair[0]!=old){assert(dup2(pair[0],old)==old);close(pair[0]);pair[0]=old;}
        complete();assert(!readable(pair[1]));close(pair[0]);close(pair[1]);mode=0;}
    for(int m:{3,4,5}){mode=m;Client c;c.request();c.ack();auto f=receive(c.peer);assert(f.op==OP_SEND_REPLY&&f.status!=0&&f.body.empty());}mode=0;
    {Client c;std::vector<uint8_t> b;wr32(b,1);wr32(b,2);c.request("PenguinFX.SendOidb",b);c.ack();assert(receive(c.peer).op==OP_SEND_REPLY);}
    {Client c;auto b=header(4,0,3);for(char ch:std::string("Echo"))b.push_back(ch);b.insert(b.end(),{7,8,9});
        for(auto byte:b)assert(write_all(c.peer,&byte,1));
        c.ack();assert(receive(c.peer).body==std::vector<uint8_t>({7,8,9}));}
    for(int field=0;field<3;++field){Client c;auto b=header(field==0?MAX_CMD+1:0,field==1?MAX_MSG+1:0,field==2?MAX_BODY+1:0);
        assert(write_all(c.peer,b.data(),b.size()));char ch;assert(read(c.peer,&ch,1)==0);}
    {int p[2];assert(socketpair(AF_UNIX,SOCK_STREAM,0,p)==0);
        assert(send_frame(p[0],OP_HELLO,0,0,0,0,"","",{}));Frame f;assert(read_frame(p[1],f)&&f.body.empty()&&f.cmd.empty());
        assert(!send_frame(p[0],1,0,0,0,0,std::string(MAX_CMD+1,'x'),"",{}));
        assert(!send_frame(p[0],1,0,0,0,0,"",std::string(MAX_MSG+1,'x'),{}));
        assert(!send_frame(p[0],1,0,0,0,0,"","",std::vector<uint8_t>(MAX_BODY+1)));
        assert(!readable(p[1]));close(p[1]);assert(!write_all(p[0],"x",1));close(p[0]);}
    {char name[]="/tmp/pfx-trans-offline-XXXXXX";int fd=mkstemp(name);assert(fd>=0);close(fd);
        assert(make_listener(name)==-1);struct stat st{};assert(lstat(name,&st)==0&&S_ISREG(st.st_mode));unlink(name);
        assert(make_listener(std::string(200,'x'))==-1);}
    std::string long_log(2048,'x');tlog("%s",long_log.c_str());
    std::cout<<"trans_offline: all tests passed (fake core, socketpair, no QQ/sl.so)\n";
}
