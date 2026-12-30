#include <string>
#include <cstdio>
static std::wstring testPhonebook;
#define DT_TEST_PHONEBOOK
#include "src/sys/windows/NativeVpn.cpp"
#define CHECK(x) do { if (!(x)) { printf("FAIL line %d\n", __LINE__); return 1; } } while (0)
int main() {
    wchar_t path[MAX_PATH]{}, dir[MAX_PATH]{}, secret[40]{};
    GUID id{};
    CHECK(SUCCEEDED(CoCreateGuid(&id)) && StringFromGUID2(id, secret, 40));
    CHECK(GetTempPathW(MAX_PATH, path) && GetTempFileNameW(path,L"vpn",0,dir));
    CHECK(DeleteFileW(dir) && CreateDirectoryW(dir,nullptr));
    testPhonebook = std::wstring(dir) + L"\\isolated.pbk";
    const auto bookPath = testPhonebook.c_str();
    for (int i=0; i<3; ++i) {
        const auto name = L"Demo " + std::to_wstring(i);
        auto rc = NativeVpn::createProfile(name,L"vpn.example.test",i==1,L"demo",secret,i==0?secret:L"",i!=1);
        printf("mode %d result %lu\n",i,rc);
        CHECK(rc==0);
        std::vector<NativeVpn::Entry> list;
        CHECK(NativeVpn::entries(list) && list.size()==1 && list.front().name==name && list.front().pptp==(i==1));
        CHECK(NativeVpn::createProfile(name,L"other.test",true,L"other",secret,L"",true)!=0);
        RASENTRYW read{};
        read.dwSize=sizeof(read);
        DWORD bytes=sizeof(read);
        CHECK(!RasGetEntryPropertiesW(bookPath,name.c_str(),&read,&bytes,nullptr,nullptr));
        CHECK(!wcscmp(read.szLocalPhoneNumber,L"vpn.example.test"));
        CHECK((read.dwfOptions & RASEO_RequireMsCHAP2) != 0);
        CHECK(!!(read.dwfOptions & RASEO_RemoteDefaultGateway) == (i!=1));
        CHECK(!!(read.dwfOptions2 & RASEO2_UsePreSharedKey) == (i==0));
        CHECK(read.dwVpnStrategy == (i==1 ? VS_PptpOnly : VS_L2tpOnly));
        CHECK(read.dwEncryptionType == ET_Require);
        RASDIALPARAMSW d{};
        d.dwSize=sizeof(d);
        wcscpy_s(d.szEntryName,name.c_str());
        BOOL saved=FALSE;
        CHECK(!RasGetEntryDialParamsW(bookPath,&d,&saved) && saved && !wcscmp(d.szUserName,L"demo"));
        SecureZeroMemory(&d,sizeof(d));
        if (!i) {
            RASCREDENTIALSW c{};
            c.dwSize=sizeof(c);
            c.dwMask=RASCM_PreSharedKey;
            CHECK(!RasGetCredentialsW(bookPath,name.c_str(),&c) && (c.dwMask & RASCM_PreSharedKey));
            SecureZeroMemory(&c,sizeof(c));
        }
        CHECK(!RasDeleteEntryW(bookPath,name.c_str()));
    }
    CHECK(NativeVpn::createProfile(L"bad",L"http://host",true,L"demo",secret,L"",true)==ERROR_INVALID_PARAMETER);
    for (auto invalid : {L"",L"First\r\nSecond",L"bad[name]",L"bad:name"}) {
        CHECK(NativeVpn::createProfile(invalid,L"host.test",true,L"demo",secret,L"",true)==ERROR_INVALID_PARAMETER);
    }
    CHECK(NativeVpn::createProfile(L"bad",L"host.test",true,L"demo",secret,secret,true)==ERROR_INVALID_PARAMETER);
    CHECK(NativeVpn::createProfile(L"bad",L"host.test",false,L"demo",L"",secret,true)==ERROR_INVALID_PARAMETER);
    SecureZeroMemory(secret,sizeof(secret));
    DeleteFileW(bookPath);
    RemoveDirectoryW(dir);
    puts("PASS: isolated creation, credentials, duplicates and validation");
}
