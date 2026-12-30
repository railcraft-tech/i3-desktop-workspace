PREFIX ?= $(HOME)/.local
BINDIR ?= $(PREFIX)/bin
LOCALEDIR ?= $(PREFIX)/share/locale
DESTDIR ?=
PROFILE ?= release
CARGO ?= cargo
DOMAIN := ui-workspace
LINGUAS := en pl de

ifeq ($(PROFILE),release)
CARGO_PROFILE_FLAGS := --release
BUILD_DIR := target/release
else ifeq ($(PROFILE),debug)
CARGO_PROFILE_FLAGS :=
BUILD_DIR := target/debug
else
$(error PROFILE must be release or debug)
endif

I3_DOCK := $(BUILD_DIR)/i3-dock
AI_TRAY_AGENTS := $(BUILD_DIR)/ai-tray-agents
I3_STATUS_AIBAR := $(BUILD_DIR)/i3-status-aibar
DATADIR ?= $(PREFIX)/share/i3-status-aibar

.PHONY: all build build-i3-dock build-ai-tray-agents build-i3-status-aibar locale install install-i3-dock install-ai-tray-agents install-i3-status-aibar install-locale uninstall clean

all: build

build: locale build-i3-dock build-ai-tray-agents build-i3-status-aibar

locale:
	@for lang in $(LINGUAS); do \
		install -d "locale/$$lang/LC_MESSAGES"; \
		msgfmt --check -o "locale/$$lang/LC_MESSAGES/$(DOMAIN).mo" "po/$$lang.po"; \
	done

build-i3-dock: locale
	$(CARGO) build $(CARGO_PROFILE_FLAGS) -p dock --bin i3-dock

build-ai-tray-agents: locale
	$(CARGO) build $(CARGO_PROFILE_FLAGS) -p ai-tray-agents --bin ai-tray-agents

build-i3-status-aibar:
	$(CARGO) build $(CARGO_PROFILE_FLAGS) -p i3-status-aibar --bin i3-status-aibar

install: install-i3-dock install-ai-tray-agents install-i3-status-aibar

install-i3-dock: build-i3-dock install-locale
	install -d "$(DESTDIR)$(BINDIR)"
	install -m 755 "$(I3_DOCK)" "$(DESTDIR)$(BINDIR)/i3-dock"

install-ai-tray-agents: build-ai-tray-agents install-locale
	install -d "$(DESTDIR)$(BINDIR)"
	install -m 755 "$(AI_TRAY_AGENTS)" "$(DESTDIR)$(BINDIR)/ai-tray-agents"

install-i3-status-aibar: build-i3-status-aibar
	install -d "$(DESTDIR)$(BINDIR)"
	install -m 755 "$(I3_STATUS_AIBAR)" "$(DESTDIR)$(BINDIR)/i3-status-aibar"
	install -d "$(DESTDIR)$(DATADIR)"
	install -m 644 "crates/status/default.rhai" "$(DESTDIR)$(DATADIR)/status.rhai"

install-locale: locale
	@for lang in $(LINGUAS); do \
		install -d "$(DESTDIR)$(LOCALEDIR)/$$lang/LC_MESSAGES"; \
		install -m 644 "locale/$$lang/LC_MESSAGES/$(DOMAIN).mo" "$(DESTDIR)$(LOCALEDIR)/$$lang/LC_MESSAGES/$(DOMAIN).mo"; \
	done

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/i3-dock" "$(DESTDIR)$(BINDIR)/ai-tray-agents" "$(DESTDIR)$(BINDIR)/i3-status-aibar"
	rm -f "$(DESTDIR)$(DATADIR)/status.rhai"
	@for lang in $(LINGUAS); do \
		rm -f "$(DESTDIR)$(LOCALEDIR)/$$lang/LC_MESSAGES/$(DOMAIN).mo"; \
	done

clean:
	$(CARGO) clean
