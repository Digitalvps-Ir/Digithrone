#include "include/ui/utils/Language.hpp"
#include "include/ui/profile/edit_direct.h"

EditDirect::EditDirect(QWidget *parent)
    : QWidget(parent),
      ui(new Ui::EditDirect) {

    ui->setupUi(this);
    Language::onRetranslate(this, [this] { if (ui != nullptr) ui->retranslateUi(this); });
}

EditDirect::~EditDirect() {
    delete ui;
}

void EditDirect::onStart(std::shared_ptr<Configs::Profile> _ent) {
    this->ent = _ent;
}

bool EditDirect::onEnd() {
    return true;
}