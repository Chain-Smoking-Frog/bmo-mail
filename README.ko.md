[English](README.md) | **한국어** | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

# bmo-mail

자체 API를 가진 하나의 서비스로서의 메일입니다. 로그인 계정마다 자기 메일함을 가지며, 메일함은 화면에서
추가하고, 계정 종류별 어댑터를 통해 읽고 쓰고 감시합니다. 첫 어댑터는 IMAP과 제출(submission)입니다. 목록의
스레드 묶기와 페이지 나누기를 직접 하고, 메일이 도착하면 필터 규칙을 실행하고, 보낸 사람의 로고를 찾고, 보낸
메시지를 계정의 실행 취소 기간 동안 붙잡아 두어 되돌릴 수 있게 하며, 무엇이 왔고 무엇이 바뀌었는지를 자체
이벤트 스트림으로 알립니다. 서비스가 호출하는 다른 서비스는 누가 무엇에 닿는지와 서버의 위임 사슬을 묻는 계정 서비스 하나입니다(`docs/api.md`, 「What the service reaches」). 호스팅 도구 `mail`은 한 사람의 감독자에게 그 사람
자신의 메일을 읽고 씁니다. 계정, 폴더, 라벨, 메시지 목록, 메시지 하나, 대화 하나, 메시지의 플래그, 라벨,
폴더를 바꾸는 일, 임시보관 메일을 만들고 고치고 파일 붙이고 보내는 일, 그리고 그 사람이 어느 날 보낸 메일인데, 보낸 메일은 그 사람의 PC에 있는 Outlook에서, 아니면 선택 사항인 페이지 토큰 서비스가 빌려주는 토큰으로
Microsoft Graph에서 읽으며, 수신기, 에이전시, 노드 서비스, 그리고 그 페이지 토큰 서비스를 거칩니다. 모든 항목은
자기가 답하는 턴(한 번의 말)의 말이 전부 그 사람 자신의 것일 때에만 그 사람을 위해 일하고, 사람이나 계정이나
소유자 키를 인자로 받지 않습니다. 그래서 그 한 사람의 말이 아닌 턴은 무엇을 읽기도 전에 거부됩니다. 배포의 코딩
하네스는 이 서비스를 MCP 서버 `bmo-mail mcp`와
`bmo-mail-mcp` 스킬로 가져가고, 콘솔은 `docs/api.md`가 정한 대로 서비스가 매니페스트와 함께 제공하는
`client/`의 번들로 화면을 가져갑니다.

## 테스트

`cargo test`는 `tests/`에 있는 서비스와 호스팅 도구의 동작 테스트를 실행합니다. 번들의 검사인 `client/`의
`bun run check`는 타입 검사를 하고, 서비스 대역을 상대로 Chromium에서 화면을 조작하는 브라우저 테스트를
실행합니다. 개인 정보 규칙(`PERSONAL-DATA.md`)은 테스트베드의 `personal-data` 검사가 지킵니다. 빌드 검사는
`cargo check --all-targets`와 번들의 타입 검사입니다.

## 구성

| 폴더 | 내용 |
|---|---|
| `src/` | 서비스, 클라이언트, OpenAPI 문서, MCP 서버와 그 명령. 자체 모듈로 나뉜 하나의 크레이트입니다 |
| `examples/` | `docs/openapi.json`이 보관하는 그대로 OpenAPI 문서를 출력하는 `openapi`, 그리고 호스팅 도구의 스키마를 도구 폴더에 쓰는 `tool_schemas` |
| `migrations/` | 저장소. 테이블은 이 구문들을 순서대로 실행해 만들어집니다 |
| `wording/` | 서비스 자체의 문구. 언어 하나당 파일 하나입니다 |
| `plugin/` | 하네스 플러그인의 스킬 `skills/bmo-mail-mcp/` |
| `skills/` | 이 서비스의 스킬, 호스팅 도구를 처음 호출할 때 세션에 건네는 것 |
| `tools/` | 호스팅 도구 `mail/`: 매니페스트, 항목마다 정한 스키마, 함께 쓰는 설명서 |
| `client/` | 콘솔 플러그인 번들: 메일 화면. 독립된 프로젝트입니다 |
| `deploy/` | 서비스의 사용자 유닛 |
| `docs/` | 서비스가 하는 일에 대한 정본 문서와 OpenAPI 문서 |
| `scripts/` | 선언물과 함께 생성되는, 이 앱을 컴퓨터에서 제거하는 절차 |
| `tests/` | 현재 있는 동작 테스트 |

루트에는 Cargo 매니페스트, `LICENSE`, `bmo-app.toml`(단 하나의 선언; `testbed.toml`, `install.toml`, `deploy/`의 유닛과 `scripts/remove.sh`는 여기서 생성된다), `rustfmt.toml`, `CLAUDE.md`,
`PERSONAL-DATA.md`, `korean-ledger.json`, `settings.toml`, 그리고 배포가 주는 로컬 설정의 예시인
`settings.local.toml.example`이 있습니다.

## 콘솔 플러그인 번들

`client/`는 bmo-ui 위의 콘솔 번들로서 메일 화면을 담습니다. 이 번들은 bmo-chat의 콘솔 면(`docs/api.md`,
「The console plugin bundle」)을 통해 bmo-ui의 콘솔 플러그인 계약(bmo-ui의 `docs/console-bundles.md`)을 지킵니다.
`bun run bundle`은 bmo-ui의 번들 빌드로 `client/console/`에서 모듈, 스타일시트, 문구, 그리고 빌드 기반이 된
레이어를 빌드하고, 서비스는 선언이 만드는 매니페스트 옆에서 이것들을 제공합니다. bmo-chat이 고정한 bmo-ui
릴리스와 bmo-text의 TypeScript 패키지 팩이 자체 설치, 타입 검사, 빌드를 위해 `client/vendor/` 아래에 있으므로,
클론한 저장소에 다른 체크아웃이 필요 없습니다. 본문의 타입은 `client/shared/openapi.ts`가 정하며, 이 파일은
`bun run openapi`가 `docs/openapi.json`에서 생성합니다. 번들의 검사는 `client/` 안에서 실행하는 `bun run check`로,
고정된 설치, 타입 검사, 브라우저 테스트로 이루어집니다.

## 문서

| 문서 | 내용 |
|---|---|
| `docs/mail.md` | 메일이 하는 일: 계정, 감시자, 읽기, 쓰기, 필터, 아바타, 화면 |
| `docs/api.md` | 라우트, 이벤트 스트림, 클라이언트, 하네스 플러그인, 서비스 자체의 문구, 저장소, 명령, 설정, 콘솔 플러그인 번들 |
| `docs/openapi.json` | 서비스 자체의 타입에서 생성한 OpenAPI 3.1 계약 |
| `PERSONAL-DATA.md` | 이 저장소에 절대 있어서는 안 되는 것: 사람의 이름, 주소, 경로, 기기나 네트워크 정보, 방 구성원이나 회사의 정보, 실제 대화의 한 줄, 그리고 이를 지키는 검사 |

## 버전

버전은 세트 전체의 것이며 빌드할 때 git 태그에서 읽고, 상태 확인, MCP 서버, `--version`이 이 버전으로
답합니다. 크레이트의 버전은 움직이지 않는 자리표시 값입니다. 버전은 bmo-chat의 `docs/conventions.md` 「Versions」가 정한 대로 소유자가 선언한
릴리스에서만 올라갑니다. 커밋, 배포, 계약 변경은 버전을 올리지 않으며, 배포는 커밋으로 구별합니다.
